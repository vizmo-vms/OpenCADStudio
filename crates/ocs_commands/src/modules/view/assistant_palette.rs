// SecurePlan CAD has no assistant: its ribbon tool is left out (DSK-02).
#![cfg_attr(feature = "secureplan", allow(dead_code))]
use crate::modules::{IconKind, ModuleEvent, ToolDef};
pub const ICON: IconKind = IconKind::Svg(include_bytes!("../../../../../assets/icons/assistant.svg"));
pub fn tool() -> ToolDef {
    ToolDef {
        id: "ASSISTANT",
        label: "Assistant",
        icon: ICON,
        event: ModuleEvent::Command("ASSISTANT".to_string()),
    }
}
