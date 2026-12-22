//! Composable `include_str!` WGSL shader bundler and headless `naga` validator.

#[cfg(not(target_arch = "wasm32"))]
use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};

/// Shared std430 ABI struct definitions, status/flag constants, and `luts` binding.
pub const ABI_TYPES_WGSL: &str = include_str!("../shaders/abi_types.wgsl");
/// Pure baseline WGSL 1.0 3x16-bit `Lcg48`, 4x16-bit `MX3`, `DepthSeedStream`, and `FastRem31`.
pub const LCG48_WGSL: &str = include_str!("../shaders/lcg48.wgsl");
/// Fast-math-immune pure-`u32` IEEE-754 `df64` math with tie-guarded `tan`/`atan`/`curve`.
pub const DF64_WGSL: &str = include_str!("../shaders/df64.wgsl");

/// Composable WGSL source linker concatenating `abi_types.wgsl`, optional
/// `lcg48.wgsl` and `df64.wgsl`, and one or more entry/helper shader modules.
#[derive(Clone, Debug, Default)]
pub struct WgslBundle {
    include_lcg48: bool,
    include_df64: bool,
    parts: Vec<String>,
}

impl WgslBundle {
    /// Starts a bundle rooted at `abi_types.wgsl`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Includes `lcg48.wgsl` after `abi_types.wgsl`.
    #[must_use]
    pub const fn with_lcg48(mut self) -> Self {
        self.include_lcg48 = true;
        self
    }

    /// Includes `df64.wgsl` after `abi_types.wgsl` (and `lcg48.wgsl` if enabled).
    #[must_use]
    pub const fn with_df64(mut self) -> Self {
        self.include_df64 = true;
        self
    }

    /// Appends a shader module or `@compute` entry-point source block.
    #[must_use]
    pub fn with_entry(mut self, source: impl Into<String>) -> Self {
        self.parts.push(source.into());
        self
    }

    /// Concatenates the selected WGSL modules into one complete WGSL source string.
    #[must_use]
    pub fn build(&self) -> String {
        let mut total = ABI_TYPES_WGSL.len() + 2;
        if self.include_lcg48 {
            total += LCG48_WGSL.len() + 2;
        }
        if self.include_df64 {
            total += DF64_WGSL.len() + 2;
        }
        for part in &self.parts {
            total += part.len() + 2;
        }
        let mut out = String::with_capacity(total);
        out.push_str(ABI_TYPES_WGSL);
        if self.include_lcg48 {
            out.push('\n');
            out.push_str(LCG48_WGSL);
        }
        if self.include_df64 {
            out.push('\n');
            out.push_str(DF64_WGSL);
        }
        for part in &self.parts {
            out.push('\n');
            out.push_str(part);
        }
        out
    }

    /// Builds and validates the bundled WGSL source with baseline WGSL 1.0
    /// capabilities (`Capabilities::empty()`, banning `enable subgroups;`).
    ///
    /// # Errors
    /// Returns a formatted diagnostic if WGSL parsing or `naga` validation fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn validate(&self) -> Result<naga::Module, String> {
        validate_wgsl_source(&self.build())
    }
}

/// Validates a parsed [`naga::Module`] under strict baseline WGSL 1.0 rules
/// (`ValidationFlags::all()`, `Capabilities::empty()` — zero extensions).
///
/// # Errors
/// Returns a formatted `naga` validation diagnostic on any error.
#[cfg(not(target_arch = "wasm32"))]
pub fn validate_wgsl_module(module: &naga::Module) -> Result<ModuleInfo, String> {
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    validator
        .validate(module)
        .map_err(|err| err.emit_to_string(""))
}

/// Parses and validates a WGSL source string via `naga::front::wgsl::parse_str`
/// and [`validate_wgsl_module`] (headless, zero-GPU, CI-safe).
///
/// # Errors
/// Returns a formatted parse or validation diagnostic on any error.
#[cfg(not(target_arch = "wasm32"))]
pub fn validate_wgsl_source(src: &str) -> Result<naga::Module, String> {
    let module = naga::front::wgsl::parse_str(src).map_err(|err| err.emit_to_string(src))?;
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    validator
        .validate(&module)
        .map_err(|err| err.emit_to_string(src))?;
    Ok(module)
}

/// Validates WGSL with `naga` on native targets; browser WebGPU validates WGSL
/// directly without pulling `naga` into the WASM bundle.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn validate_wgsl_checked(src: &str) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = validate_wgsl_source(src)?;
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = src;
    }
    Ok(())
}
