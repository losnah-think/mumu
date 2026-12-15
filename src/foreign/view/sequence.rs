use super::Record;
use crate::Diagram;

pub(super) fn project(_family: &str,_text: &str,_rows:&[Record])->Option<Diagram> {None}
pub(super) fn context(_family: &str,_text: &str,_rows:&[Record],_d:&mut Diagram)->Option<(Vec<serde_json::Value>,Vec<usize>)>{None}
