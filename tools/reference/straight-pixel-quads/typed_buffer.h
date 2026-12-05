// Fixed typed views for the synthetic pixel buffer-load matrix.
struct TypedPixelBuffer {
    ComPtr<ID3D12Resource> data, seed;
    ComPtr<ID3D12DescriptorHeap> heap;

    void bind(ID3D12Device* device, ID3D12GraphicsCommandList* list, bool uav, bool store) {
        std::vector<float> values{1.25f, 2.5f, 3.75f, 4.f, 5.5f, 6.75f, 7.f, 8.25f};
        if (store) values.assign(16 * 16 * 4, 0.f);
        const auto size = UINT(values.size() * sizeof(float));
        seed = buffer(device, size, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        upload(seed.Get(), values.data(), size);
        if (uav) {
            data = buffer(device, size, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COPY_DEST,
                          D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
            list->CopyResource(data.Get(), seed.Get());
            transition(list, data.Get(), D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        } else {
            data = seed;
        }
        D3D12_DESCRIPTOR_HEAP_DESC desc{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 1,
                                      D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, 0};
        check(device->CreateDescriptorHeap(&desc, IID_PPV_ARGS(&heap)), "typed pixel buffer heap");
        auto slot = heap->GetCPUDescriptorHandleForHeapStart();
        if (uav) {
            D3D12_UNORDERED_ACCESS_VIEW_DESC view{};
            view.Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
            view.ViewDimension = D3D12_UAV_DIMENSION_BUFFER;
            view.Buffer.NumElements = size / (4 * sizeof(float));
            device->CreateUnorderedAccessView(data.Get(), nullptr, &view, slot);
        } else {
            D3D12_SHADER_RESOURCE_VIEW_DESC view{};
            view.Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
            view.ViewDimension = D3D12_SRV_DIMENSION_BUFFER;
            view.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            view.Buffer.NumElements = size / (4 * sizeof(float));
            device->CreateShaderResourceView(data.Get(), &view, slot);
        }
        ID3D12DescriptorHeap* heaps[]{heap.Get()};
        list->SetDescriptorHeaps(1, heaps);
        list->SetGraphicsRootDescriptorTable(0, heap->GetGPUDescriptorHandleForHeapStart());
    }
};
