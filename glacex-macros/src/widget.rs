use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{DeriveInput, Field, Type};

use crate::util::{generic_arg, named_fields, root, support, type_is};

const VALID_KEYS: &str = "focusable";

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let fields = named_fields(&input, "Widget")?;
    let focusable = parse_attributes(&input)?;
    let support = support();
    let root = root();

    let mut builders = Vec::new();
    let mut overrides = Vec::new();
    let is_container = fields
        .iter()
        .any(|field| field.ident.as_ref().is_some_and(|name| name == "children"));

    for field in &fields {
        let Some(name) = field.ident.as_ref() else {
            continue;
        };
        match name.to_string().as_str() {
            "id" => {
                expect_option_of(field, "Id", "`id` must be `Option<Id>`")?;
                builders.push(quote! {
                    /// Names this widget, so the app can find its state and interaction.
                    pub fn id(mut self, id: impl #root::IntoId) -> Self {
                        self.id = ::core::option::Option::Some(#root::IntoId::into_id(id));
                        self
                    }
                });
                overrides.push(quote! {
                    fn explicit_id(&self) -> ::core::option::Option<#root::Id> {
                        self.id
                    }
                });
            }
            "disabled" => {
                if !type_is(&field.ty, "bool") {
                    return Err(syn::Error::new(
                        field.ty.span(),
                        "`disabled` must be `bool`",
                    ));
                }
                builders.push(quote! {
                    pub fn disabled(mut self, disabled: bool) -> Self {
                        self.disabled = disabled;
                        self
                    }
                });
                overrides.push(quote! {
                    fn is_disabled(&self) -> bool {
                        self.disabled
                    }
                });
            }
            "layout" => {
                if !type_is(&field.ty, "LayoutProps") {
                    return Err(syn::Error::new(
                        field.ty.span(),
                        "`layout` must be `LayoutProps`",
                    ));
                }
                builders.push(quote! {
                    pub fn width(mut self, width: impl ::core::convert::Into<#root::Length>) -> Self {
                        self.layout.width = width.into();
                        self
                    }
                    pub fn height(mut self, height: impl ::core::convert::Into<#root::Length>) -> Self {
                        self.layout.height = height.into();
                        self
                    }
                    pub fn margin(mut self, margin: impl #root::IntoEdges) -> Self {
                        self.layout.margin = margin.into_edges();
                        self
                    }
                    pub fn visible(mut self, visible: bool) -> Self {
                        self.layout.visible = visible;
                        self
                    }
                    pub fn flex(mut self, flex: f32) -> Self {
                        self.layout.flex = flex;
                        self
                    }
                });
                if is_container {
                    builders.push(quote! {
                        pub fn padding(mut self, padding: impl #root::IntoEdges) -> Self {
                            self.layout.padding = ::core::option::Option::Some(padding.into_edges());
                            self
                        }
                    });
                }
                overrides.push(quote! {
                    fn layout_props(&self) -> #support::LayoutProps {
                        self.layout
                    }
                });
            }
            "style" => {
                if let Some(inner) = generic_arg(&field.ty, "Option") {
                    builders.push(quote! {
                        pub fn style(mut self, style: #inner) -> Self {
                            self.style = ::core::option::Option::Some(style);
                            self
                        }
                    });
                } else {
                    let ty = &field.ty;
                    builders.push(quote! {
                        pub fn style(mut self, style: #ty) -> Self {
                            self.style = style;
                            self
                        }
                    });
                }
            }
            "tooltip" => {
                let Some(inner) = generic_arg(&field.ty, "Option") else {
                    return Err(syn::Error::new(
                        field.ty.span(),
                        "`tooltip` must be `Option<..>`",
                    ));
                };
                builders.push(quote! {
                    pub fn tooltip(mut self, tooltip: impl ::core::convert::Into<#inner>) -> Self {
                        self.tooltip = ::core::option::Option::Some(tooltip.into());
                        self
                    }
                });
            }
            _ => {}
        }
    }

    if focusable {
        overrides.push(quote! {
            fn is_focusable(&self) -> bool {
                true
            }
        });
    }

    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let builders_impl = if builders.is_empty() {
        quote!()
    } else {
        quote! {
            impl #impl_generics #name #type_generics #where_clause {
                #(#builders)*
            }
        }
    };

    Ok(quote! {
        #builders_impl

        impl #impl_generics #support::Capabilities for #name #type_generics #where_clause {
            #(#overrides)*
        }
    })
}

/// Reads `#[widget(..)]`. Returns whether `focusable` was given.
fn parse_attributes(input: &DeriveInput) -> syn::Result<bool> {
    let mut focusable = false;
    for attribute in &input.attrs {
        if !attribute.path().is_ident("widget") {
            continue;
        }
        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("focusable") {
                focusable = true;
                Ok(())
            } else {
                Err(meta.error(format!(
                    "unknown `widget` key; the valid keys are: {VALID_KEYS}"
                )))
            }
        })?;
    }
    Ok(focusable)
}

fn expect_option_of(field: &Field, inner: &str, message: &str) -> syn::Result<()> {
    match generic_arg(&field.ty, "Option") {
        Some(ty) if type_is(ty, inner) => Ok(()),
        _ => Err(syn::Error::new(
            field.ty.span(),
            format!("{message}, found `{}`", type_to_string(&field.ty)),
        )),
    }
}

fn type_to_string(ty: &Type) -> String {
    quote!(#ty).to_string().replace(' ', "")
}
