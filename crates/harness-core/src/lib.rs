//! Provider-neutral agent harness. This crate does not depend on GPUI.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn reports_package_version() {
        assert_eq!(VERSION, "0.1.0");
    }
}
