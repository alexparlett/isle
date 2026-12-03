//! The search field: a `TextField` in its search look.

use freya::prelude::*;

use crate::TextField;

#[derive(Clone, PartialEq)]
pub struct SearchField {
    pub value: Writable<String>,
    pub placeholder: String,
    pub width: f32,
    /// Takes the keyboard as it appears.
    pub focus: bool,
}

impl Component for SearchField {
    fn render(&self) -> impl IntoElement {
        TextField::new(self.value.clone(), self.placeholder.clone())
            .placeholder(self.placeholder.clone())
            .width(Size::px(self.width))
            .focused(self.focus)
            .search()
    }
}
