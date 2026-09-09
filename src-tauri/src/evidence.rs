//! Native-test evidence only. Never exposes inspected bytes in reports.
use zeroize::Zeroizing;
pub fn contains_private(bytes:&[u8],text:&str)->bool{
    if text.is_empty(){return false;}
    let utf16:Vec<u16>=text.encode_utf16().collect();
    let variants=[
        Zeroizing::new(text.as_bytes().to_vec()),
        Zeroizing::new(utf16.iter().flat_map(|c|c.to_le_bytes()).collect()),
        Zeroizing::new(utf16.iter().flat_map(|c|c.to_be_bytes()).collect()),
        Zeroizing::new(serde_json::to_vec(text).unwrap()),
        Zeroizing::new(utf16.iter().map(|c|format!("\\u{c:04x}")).collect::<String>().into_bytes()),
        Zeroizing::new(utf16.iter().map(|c|format!("\\u{c:04X}")).collect::<String>().into_bytes()),
    ];
    variants.iter().any(|value|bytes.windows(value.len()).any(|window|window==value.as_slice()))
}
