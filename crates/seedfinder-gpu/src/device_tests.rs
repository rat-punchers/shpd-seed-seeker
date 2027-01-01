//! Unit tests for adapter tier classification and Stage-A batch sizing.

use super::{
    DEFAULT_DISCRETE_STAGE_A_BATCH, DEFAULT_INTEGRATED_STAGE_A_BATCH, DEFAULT_MOBILE_STAGE_A_BATCH,
    GpuAdapterClass, GpuDeviceInfo,
};

fn mock_adapter(
    adapter_name: &str,
    backend: &str,
    device_type: &str,
    driver: &str,
) -> GpuDeviceInfo {
    GpuDeviceInfo {
        adapter_name: adapter_name.to_owned(),
        backend: backend.to_owned(),
        device_type: device_type.to_owned(),
        driver: driver.to_owned(),
        driver_info: String::new(),
        max_compute_workgroup_storage_size: 16_384,
        max_buffer_size: 256 * 1024 * 1024,
        max_storage_buffer_binding_size: 128 * 1024 * 1024,
        max_compute_invocations_per_workgroup: 256,
    }
}

#[test]
fn discrete_adapters_select_one_million_stage_a_batch() {
    for (name, backend, driver) in [
        ("NVIDIA GeForce GTX 1660 SUPER", "Vulkan", "NVIDIA"),
        ("NVIDIA GeForce RTX 4080", "Dx12", ""),
        ("AMD Radeon RX 7900 XTX", "Vulkan", "radv"),
        (
            "Intel(R) Arc(TM) A770 Graphics",
            "Vulkan",
            "Intel open-source Mesa driver",
        ),
    ] {
        let info = mock_adapter(name, backend, "DiscreteGpu", driver);
        assert!(info.is_discrete(), "{name}");
        assert!(!info.is_mobile_tile_gpu(), "{name}");
        assert!(!info.is_integrated(), "{name}");
        assert_eq!(info.adapter_class(), GpuAdapterClass::Discrete, "{name}");
        assert_eq!(
            info.recommended_stage_a_batch(),
            DEFAULT_DISCRETE_STAGE_A_BATCH,
            "{name}"
        );
        assert_eq!(info.recommended_stage_a_batch(), 1_048_576, "{name}");
    }
}

#[test]
fn mobile_tile_adapters_select_131k_stage_a_batch() {
    let adapters = [
        (
            "Adreno (TM) 640",
            "Vulkan",
            "IntegratedGpu",
            "Qualcomm Technologies Inc. Adreno Vulkan Driver",
        ),
        ("Adreno (TM) 740", "Vulkan", "IntegratedGpu", "turnip"),
        ("Mali-G78", "Vulkan", "IntegratedGpu", "ARM"),
        ("Mali-G710 MC10", "Vulkan", "Other", "ARM"),
        ("Immortalis-G720 MC12", "Vulkan", "IntegratedGpu", "ARM"),
        (
            "PowerVR Rogue GE8320",
            "Vulkan",
            "IntegratedGpu",
            "Imagination",
        ),
        ("Samsung Xclipse 940", "Vulkan", "IntegratedGpu", "Samsung"),
        ("Maleoon 910", "Vulkan", "IntegratedGpu", "Huawei"),
        (
            "Generic SoC Vulkan",
            "Vulkan",
            "IntegratedGpu",
            "Qualcomm Adreno Vulkan Driver",
        ),
    ];
    for (name, backend, device_type, driver) in adapters {
        let info = mock_adapter(name, backend, device_type, driver);
        assert!(!info.is_discrete(), "{name}");
        assert!(info.is_hardware(), "{name}");
        assert!(info.is_mobile_tile_gpu(), "{name}");
        assert!(!info.is_integrated(), "{name}");
        assert_eq!(info.adapter_class(), GpuAdapterClass::MobileTile, "{name}");
        assert_eq!(
            info.recommended_stage_a_batch(),
            DEFAULT_MOBILE_STAGE_A_BATCH,
            "{name}"
        );
        assert_eq!(info.recommended_stage_a_batch(), 131_072, "{name}");
    }
}

#[test]
fn desktop_integrated_adapters_select_expected_tier() {
    let expected_mobile = cfg!(any(target_os = "android", target_os = "ios"));
    let expected_batch = if expected_mobile {
        DEFAULT_MOBILE_STAGE_A_BATCH
    } else {
        DEFAULT_INTEGRATED_STAGE_A_BATCH
    };
    let expected_class = if expected_mobile {
        GpuAdapterClass::MobileTile
    } else {
        GpuAdapterClass::Integrated
    };
    for (name, backend, driver) in [
        ("Apple M4 Pro", "Metal", ""),
        ("Intel(R) Iris(R) Xe Graphics", "Dx12", ""),
        ("AMD Radeon 780M Graphics", "Vulkan", "radv"),
    ] {
        let info = mock_adapter(name, backend, "IntegratedGpu", driver);
        assert!(!info.is_discrete(), "{name}");
        assert_eq!(info.is_mobile_tile_gpu(), expected_mobile, "{name}");
        assert_eq!(info.adapter_class(), expected_class, "{name}");
        assert_eq!(info.is_integrated(), !expected_mobile, "{name}");
        assert_eq!(info.recommended_stage_a_batch(), expected_batch, "{name}");
    }
}

#[test]
fn software_adapters_are_not_classified_as_mobile_tile_gpus() {
    let info = mock_adapter(
        "llvmpipe (LLVM 19.1.0, 256 bits)",
        "Vulkan",
        "Cpu",
        "llvmpipe",
    );
    assert!(!info.is_hardware());
    assert!(!info.is_discrete());
    assert!(!info.is_mobile_tile_gpu());
    assert!(!info.is_integrated());
    assert_eq!(info.adapter_class(), GpuAdapterClass::Software);
    assert_eq!(
        info.recommended_stage_a_batch(),
        DEFAULT_INTEGRATED_STAGE_A_BATCH
    );
}
