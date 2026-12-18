//! CEF requires identical custom schemes in every process. Only the browser
//! process installs the factory that can dispatch shell commands.

use cef::*;
use std::os::raw::c_int;

pub fn register_browserin(registrar: Option<&mut SchemeRegistrar>) {
    if let Some(reg) = registrar {
        reg.add_custom_scheme(
            Some(&CefString::from("browserin")),
            custom_scheme_options_c_int(),
        );
    }
}

fn custom_scheme_options_c_int() -> c_int {
    let raw_bits = [
        SchemeOptions::STANDARD,
        SchemeOptions::DISPLAY_ISOLATED,
        SchemeOptions::SECURE,
        SchemeOptions::CORS_ENABLED,
        SchemeOptions::FETCH_ENABLED,
    ]
    .into_iter()
    .fold(0_u32, |acc, opt| {
        acc | u32::from_le_bytes(opt.get_raw().to_le_bytes())
    });
    c_int::from_le_bytes(raw_bits.to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_scheme_options_c_int_sets_all_required_flags() {
        let bits = custom_scheme_options_c_int();
        let expected = [
            SchemeOptions::STANDARD,
            SchemeOptions::DISPLAY_ISOLATED,
            SchemeOptions::SECURE,
            SchemeOptions::CORS_ENABLED,
            SchemeOptions::FETCH_ENABLED,
        ];
        for flag in expected {
            let raw = c_int::from_le_bytes(flag.get_raw().to_le_bytes());
            assert_ne!(raw, 0);
            assert_eq!(bits & raw, raw);
        }
    }
}
