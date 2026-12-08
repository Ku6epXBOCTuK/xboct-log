#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolDoc {
    pub summary: &'static str,
    pub body: &'static str,
}
