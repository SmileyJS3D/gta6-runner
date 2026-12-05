#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <wrl/client.h>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

using Microsoft::WRL::ComPtr;

namespace {

constexpr UINT kSampleCount = 300;

std::string format_hresult(HRESULT result) {
    std::ostringstream text;
    text << "0x" << std::hex << std::uppercase
         << static_cast<unsigned long>(result);
    return text.str();
}

void check_hresult(HRESULT result, const char* operation) {
    if (FAILED(result)) {
        throw std::runtime_error(
            std::string(operation) + " failed with HRESULT " +
            format_hresult(result));
    }
}

struct HandleGuard {
    HANDLE value;

    ~HandleGuard() {
        if (value) {
            CloseHandle(value);
        }
    }
};

struct Summary {
    double mean = 0.0;
    double p95 = 0.0;
    double maximum = 0.0;
};

Summary summarize(std::vector<double> values) {
    if (values.empty()) {
        throw std::runtime_error("no timing samples were collected");
    }

    double total = 0.0;
    for (double value : values) {
        total += value;
    }
    std::sort(values.begin(), values.end());

    const size_t p95_index = std::min(
        values.size() - 1,
        static_cast<size_t>(
            std::ceil(static_cast<double>(values.size()) * 0.95)) -
            1);
    return {
        total / static_cast<double>(values.size()),
        values[p95_index],
        values.back()};
}

void print_summary(const char* name, const std::vector<double>& values) {
    const Summary result = summarize(values);
    std::cout << name << "_mean_ms=" << std::fixed << std::setprecision(4)
              << result.mean << '\n'
              << name << "_p95_ms=" << result.p95 << '\n'
              << name << "_max_ms=" << result.maximum << '\n';
}

void print_adapter_name(IDXGIFactory4* factory, LUID target_luid) {
    for (UINT index = 0;; ++index) {
        ComPtr<IDXGIAdapter1> adapter;
        const HRESULT result = factory->EnumAdapters1(index, &adapter);
        if (result == DXGI_ERROR_NOT_FOUND) {
            break;
        }
        check_hresult(result, "IDXGIFactory4::EnumAdapters1");

        DXGI_ADAPTER_DESC1 desc{};
        check_hresult(adapter->GetDesc1(&desc), "IDXGIAdapter1::GetDesc1");
        if (desc.AdapterLuid.LowPart == target_luid.LowPart &&
            desc.AdapterLuid.HighPart == target_luid.HighPart) {
            const int length = WideCharToMultiByte(
                CP_UTF8, 0, desc.Description, -1, nullptr, 0, nullptr, nullptr);
            if (length <= 1) {
                return;
            }
            std::string name(static_cast<size_t>(length), '\0');
            WideCharToMultiByte(
                CP_UTF8, 0, desc.Description, -1, name.data(), length,
                nullptr, nullptr);
            name.pop_back();
            std::cout << "gpu_name=" << name << '\n'
                      << "gpu_vendor_id=0x" << std::hex << desc.VendorId
                      << std::dec << '\n';
            return;
        }
    }
}

void run_probe() {
    ComPtr<ID3D12Device> device;
    check_hresult(
        D3D12CreateDevice(
            nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device)),
        "D3D12CreateDevice");

    ComPtr<IDXGIFactory4> factory;
    check_hresult(
        CreateDXGIFactory1(IID_PPV_ARGS(&factory)),
        "CreateDXGIFactory1");
    print_adapter_name(factory.Get(), device->GetAdapterLuid());

    D3D12_COMMAND_QUEUE_DESC queue_desc{};
    queue_desc.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
    queue_desc.Priority = D3D12_COMMAND_QUEUE_PRIORITY_NORMAL;

    ComPtr<ID3D12CommandQueue> queue;
    check_hresult(
        device->CreateCommandQueue(
            &queue_desc, IID_PPV_ARGS(&queue)),
        "ID3D12Device::CreateCommandQueue");

    UINT64 timestamp_frequency = 0;
    check_hresult(
        queue->GetTimestampFrequency(&timestamp_frequency),
        "ID3D12CommandQueue::GetTimestampFrequency");
    if (timestamp_frequency == 0) {
        throw std::runtime_error("D3D12 returned a zero timestamp frequency");
    }

    D3D12_QUERY_HEAP_DESC query_desc{};
    query_desc.Type = D3D12_QUERY_HEAP_TYPE_TIMESTAMP;
    query_desc.Count = 2;

    ComPtr<ID3D12QueryHeap> query_heap;
    check_hresult(
        device->CreateQueryHeap(&query_desc, IID_PPV_ARGS(&query_heap)),
        "ID3D12Device::CreateQueryHeap");

    D3D12_HEAP_PROPERTIES heap_properties{};
    heap_properties.Type = D3D12_HEAP_TYPE_READBACK;
    heap_properties.CreationNodeMask = 1;
    heap_properties.VisibleNodeMask = 1;

    D3D12_RESOURCE_DESC readback_desc{};
    readback_desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
    readback_desc.Width = sizeof(UINT64) * 2;
    readback_desc.Height = 1;
    readback_desc.DepthOrArraySize = 1;
    readback_desc.MipLevels = 1;
    readback_desc.SampleDesc.Count = 1;
    readback_desc.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;

    ComPtr<ID3D12Resource> readback;
    check_hresult(
        device->CreateCommittedResource(
            &heap_properties,
            D3D12_HEAP_FLAG_NONE,
            &readback_desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
            nullptr,
            IID_PPV_ARGS(&readback)),
        "ID3D12Device::CreateCommittedResource");

    ComPtr<ID3D12CommandAllocator> allocator;
    check_hresult(
        device->CreateCommandAllocator(
            D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator)),
        "ID3D12Device::CreateCommandAllocator");

    ComPtr<ID3D12GraphicsCommandList> command_list;
    check_hresult(
        device->CreateCommandList(
            0,
            D3D12_COMMAND_LIST_TYPE_DIRECT,
            allocator.Get(),
            nullptr,
            IID_PPV_ARGS(&command_list)),
        "ID3D12Device::CreateCommandList");
    check_hresult(command_list->Close(), "ID3D12GraphicsCommandList::Close");

    ComPtr<ID3D12Fence> fence;
    check_hresult(
        device->CreateFence(
            0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)),
        "ID3D12Device::CreateFence");

    HandleGuard event{CreateEventW(nullptr, FALSE, FALSE, nullptr)};
    if (!event.value) {
        throw std::runtime_error(
            "CreateEventW failed with Windows error " +
            std::to_string(GetLastError()));
    }

    std::vector<double> queue_completion_ms;
    std::vector<double> gpu_marker_span_ms;
    queue_completion_ms.reserve(kSampleCount);
    gpu_marker_span_ms.reserve(kSampleCount);

    for (UINT64 sample = 0; sample < kSampleCount; ++sample) {
        check_hresult(
            allocator->Reset(),
            "ID3D12CommandAllocator::Reset");
        check_hresult(
            command_list->Reset(allocator.Get(), nullptr),
            "ID3D12GraphicsCommandList::Reset");
        command_list->EndQuery(
            query_heap.Get(), D3D12_QUERY_TYPE_TIMESTAMP, 0);
        command_list->EndQuery(
            query_heap.Get(), D3D12_QUERY_TYPE_TIMESTAMP, 1);
        command_list->ResolveQueryData(
            query_heap.Get(),
            D3D12_QUERY_TYPE_TIMESTAMP,
            0,
            2,
            readback.Get(),
            0);
        check_hresult(
            command_list->Close(),
            "ID3D12GraphicsCommandList::Close");

        ID3D12CommandList* lists[] = {command_list.Get()};
        const auto start = std::chrono::steady_clock::now();
        queue->ExecuteCommandLists(1, lists);
        const UINT64 fence_value = sample + 1;
        check_hresult(
            queue->Signal(fence.Get(), fence_value),
            "ID3D12CommandQueue::Signal");
        check_hresult(
            fence->SetEventOnCompletion(fence_value, event.value),
            "ID3D12Fence::SetEventOnCompletion");
        if (WaitForSingleObject(event.value, INFINITE) != WAIT_OBJECT_0) {
            throw std::runtime_error(
                "WaitForSingleObject failed with Windows error " +
                std::to_string(GetLastError()));
        }
        const auto completed = std::chrono::steady_clock::now();
        queue_completion_ms.push_back(
            std::chrono::duration<double, std::milli>(completed - start)
                .count());

        D3D12_RANGE read_range{0, sizeof(UINT64) * 2};
        void* mapped = nullptr;
        check_hresult(
            readback->Map(0, &read_range, &mapped),
            "ID3D12Resource::Map");
        const auto* timestamps = static_cast<const UINT64*>(mapped);
        const UINT64 elapsed_ticks = timestamps[1] - timestamps[0];
        D3D12_RANGE no_write{0, 0};
        readback->Unmap(0, &no_write);
        gpu_marker_span_ms.push_back(
            static_cast<double>(elapsed_ticks) * 1000.0 /
            static_cast<double>(timestamp_frequency));
    }

    std::cout << "probe=d3d12-empty-timestamp-pair\n"
              << "samples=" << kSampleCount << '\n'
              << "gpu_timestamp_frequency_hz=" << timestamp_frequency << '\n'
              << "game_execution=unsupported\n"
              << "input_to_photon=not_measured\n";
    print_summary("queue_submit_to_fence", queue_completion_ms);
    print_summary("gpu_empty_marker_span", gpu_marker_span_ms);
}

}  // namespace

int main() {
    try {
        run_probe();
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "error: " << error.what() << '\n';
        return 1;
    }
}
