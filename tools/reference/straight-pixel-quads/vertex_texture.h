#pragma once

// Float4 vertex positions in two heap Texture1D views. The selected descriptor
// and mip change the triangle's extent, making both indices visible in readback.
struct VertexTexture {
    ComPtr<ID3D12Resource> images[2], uploads[2];
    ComPtr<ID3D12DescriptorHeap> heap;

    void bind(ID3D12Device* device, ID3D12GraphicsCommandList* list, bool clipped) {
        D3D12_DESCRIPTOR_HEAP_DESC hd{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 2,
                                     D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, 0};
        check(device->CreateDescriptorHeap(&hd, IID_PPV_ARGS(&heap)), "vertex texture heap");
        auto slot = heap->GetCPUDescriptorHandleForHeapStart();
        for (UINT index = 0; index < 2; ++index) {
            D3D12_RESOURCE_DESC desc{};
            desc.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE1D;
            desc.Width = 8;
            desc.Height = desc.DepthOrArraySize = 1;
            desc.MipLevels = 2;
            desc.Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
            desc.SampleDesc.Count = 1;
            D3D12_HEAP_PROPERTIES hp{};
            hp.Type = D3D12_HEAP_TYPE_DEFAULT;
            hp.CreationNodeMask = hp.VisibleNodeMask = 1;
            check(device->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &desc,
                  D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&images[index])), "vertex texture");
            D3D12_PLACED_SUBRESOURCE_FOOTPRINT layouts[2]{};
            UINT64 size{};
            device->GetCopyableFootprints(&desc, 0, 2, 0, layouts, nullptr, nullptr, &size);
            std::vector<unsigned char> data(SIZE_T(size), 0);
            for (UINT level = 0; level < 2; ++level) {
                const float right = level ? (index ? 1.f : -.5f) : (index ? 3.f : .5f);
                const float positions[3][4]{{-1, 1, 0, 1}, {right, 1, 0, 1}, {-1, -3, 0, 1}};
                std::memcpy(data.data() + layouts[level].Offset, positions, sizeof(positions));
            }
            uploads[index] = buffer(device, UINT(size), D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            upload(uploads[index].Get(), data.data(), data.size());
            for (UINT level = 0; level < 2; ++level) {
                D3D12_TEXTURE_COPY_LOCATION from{}, to{};
                from.pResource = uploads[index].Get();
                from.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
                from.PlacedFootprint = layouts[level];
                to.pResource = images[index].Get();
                to.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
                to.SubresourceIndex = level;
                list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
            }
            transition(list, images[index].Get(), D3D12_RESOURCE_STATE_COPY_DEST,
                       D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
            D3D12_SHADER_RESOURCE_VIEW_DESC view{};
            view.Format = desc.Format;
            view.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE1D;
            view.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            view.Texture1D.MipLevels = 2;
            device->CreateShaderResourceView(images[index].Get(), &view, slot);
            slot.ptr += device->GetDescriptorHandleIncrementSize(hd.Type);
        }
        ID3D12DescriptorHeap* heaps[]{heap.Get()};
        list->SetDescriptorHeaps(1, heaps);
        list->SetGraphicsRoot32BitConstant(0, UINT(!clipped), 0);
    }
};
