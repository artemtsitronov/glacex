use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Field, Type};

use crate::util::{generic_arg, named_fields, root, support, type_is, wrong_type};

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let fields = named_fields(&input, "Widget")?;
    reject_attributes(&input)?;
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
                if !generic_arg(&field.ty, "Option").is_some_and(|inner| type_is(inner, "Id")) {
                    return Err(wrong_type(field, "`id` must be `Option<Id>`"));
                }
                builders.push(quote! {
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
                    return Err(wrong_type(field, "`disabled` must be `bool`"));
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
            "focusable" => {
                if !type_is(&field.ty, "bool") {
                    return Err(wrong_type(field, "`focusable` must be `bool`"));
                }
                builders.push(quote! {
                    pub fn focusable(mut self, focusable: bool) -> Self {
                        self.focusable = focusable;
                        self
                    }
                });
                overrides.push(quote! {
                    fn is_focusable(&self) -> bool {
                        self.focusable
                    }
                });
            }
            "default_focused" => {
                if !type_is(&field.ty, "bool") {
                    return Err(wrong_type(field, "`default_focused` must be `bool`"));
                }
                builders.push(quote! {
                    pub fn default_focused(mut self, default_focused: bool) -> Self {
                        self.default_focused = default_focused;
                        self
                    }
                });
                overrides.push(quote! {
                    fn is_default_focused(&self) -> bool {
                        self.default_focused
                    }
                });
            }
            "layout" => {
                if !type_is(&field.ty, "LayoutProps") {
                    return Err(wrong_type(field, "`layout` must be `LayoutProps`"));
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
                builders.push(style_builder(field)?);
            }
            _ => {}
        }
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

fn style_builder(field: &Field) -> syn::Result<TokenStream> {
    if let Some(inner) = generic_arg(&field.ty, "Option").filter(|inner| is_style(inner)) {
        return Ok(quote! {
            pub fn style(mut self, style: #inner) -> Self {
                self.style = ::core::option::Option::Some(style);
                self
            }
        });
    }
    if !is_style(&field.ty) {
        return Err(wrong_type(
            field,
            "`style` must be `..Style` or `Option<..Style>`",
        ));
    }
    let style_type = &field.ty;
    Ok(quote! {
        pub fn style(mut self, style: #style_type) -> Self {
            self.style = style;
            self
        }
    })
}

fn is_style(ty: &Type) -> bool {
    match ty {
        Type::Path(path) if path.qself.is_none() => {
            path.path.segments.last().is_some_and(|segment| {
                segment.arguments.is_none() && segment.ident.to_string().ends_with("Style")
            })
        }
        _ => false,
    }
}

fn reject_attributes(input: &DeriveInput) -> syn::Result<()> {
    match input
        .attrs
        .iter()
        .find(|attribute| attribute.path().is_ident("widget"))
    {
        Some(attribute) => Err(syn::Error::new_spanned(
            attribute,
            "#[derive(Widget)] takes no `#[widget(..)]` attribute: \
             a capability comes from its field, for example `focusable: bool`",
        )),
        None => Ok(()),
    }
}
