use model::NodeId;

pub fn server(node: NodeId) -> String {
    format!("S{}", u16::from(node) + 1)
}

pub fn client(client: u8) -> String {
    format!("C{}", u16::from(client) + 1)
}

pub fn key(key: u8) -> String {
    match key {
        0 => "x".into(),
        1 => "y".into(),
        2 => "z".into(),
        3 => "w".into(),
        _ => format!("k{key}"),
    }
}
