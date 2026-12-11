mod state;
mod style;
mod util;
mod widget;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

#[proc_macro_derive(Widget, attributes(widget))]
pub fn derive_widget(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    widget::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Getters, setters and change tracking for state the app can read and set.
#[proc_macro_derive(State, attributes(state))]
pub fn derive_state(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    state::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// One builder per field, plus partial override against the theme's style.
#[proc_macro_derive(Style)]
pub fn derive_style(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    style::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
