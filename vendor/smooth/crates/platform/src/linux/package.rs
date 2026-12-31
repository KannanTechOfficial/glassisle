pub const STORE: bool = match option_env!("UTILITY_EDITION") {
    Some(e) => matches!(e.as_bytes(), b"store"),
    None => false,
};
