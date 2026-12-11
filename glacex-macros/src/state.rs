use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{DeriveInput, Expr, Field, Token, Type, parenthesized};

use crate::util::{field_of_type, named_fields, support};

#[derive(Default)]
struct FieldOptions {
    readonly: bool,
    copy: bool,
    clamp: Option<(Expr, Expr)>,
}

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let fields = named_fields(&input, "State")?;
    let support = support();
    let changed = field_of_type(
        &fields,
        "Changed",
        &input.ident,
        "#[derive(State)] needs a field of type `Changed`, for example `changed: Changed`",
    )?;
    let changed_name = changed.ident.as_ref().expect("named field");

    let mut accessors = Vec::new();
    for field in &fields {
        let name = field.ident.as_ref().expect("named field");
        if name == changed_name {
            continue;
        }
        let options = parse_field_options(field)?;
        let ty = &field.ty;

        let getter = if options.copy || is_primitive(ty) {
            quote! {
                pub fn #name(&self) -> #ty {
                    self.#name
                }
            }
        } else {
            quote! {
                pub fn #name(&self) -> &#ty {
                    &self.#name
                }
            }
        };
        accessors.push(getter);

        if options.readonly {
            continue;
        }
        let setter_name = format_ident!("set_{}", name);
        let clamp = options.clamp.map(|(low, high)| {
            quote! { let value = value.clamp(#low, #high); }
        });
        accessors.push(quote! {
            pub fn #setter_name(&mut self, value: #ty) {
                #clamp
                if self.#name != value {
                    self.#name = value;
                    self.#changed_name.mark();
                }
            }
        });
    }

    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #name #type_generics #where_clause {
            #(#accessors)*
        }

        impl #impl_generics #support::State for #name #type_generics #where_clause {
            fn take_changed(&mut self) -> bool {
                self.#changed_name.take()
            }
        }
    })
}

fn parse_field_options(field: &Field) -> syn::Result<FieldOptions> {
    let mut options = FieldOptions::default();
    for attribute in &field.attrs {
        if !attribute.path().is_ident("state") {
            continue;
        }
        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("readonly") {
                options.readonly = true;
            } else if meta.path.is_ident("copy") {
                options.copy = true;
            } else if meta.path.is_ident("clamp") {
                let content;
                parenthesized!(content in meta.input);
                let low: Expr = content.parse()?;
                content.parse::<Token![,]>()?;
                let high: Expr = content.parse()?;
                options.clamp = Some((low, high));
            } else {
                return Err(meta.error(
                    "unknown `state` key; the valid keys are: readonly, copy, clamp(MIN, MAX)",
                ));
            }
            Ok(())
        })?;
    }
    if options.readonly && options.clamp.is_some() {
        return Err(syn::Error::new(
            field.span(),
            "`clamp` does nothing on a `readonly` field (it has no setter)",
        ));
    }
    Ok(options)
}

/// Types that are `Copy` and cheap, so the getter can return them by value.
fn is_primitive(ty: &Type) -> bool {
    const PRIMITIVES: &[&str] = &[
        "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16",
        "u32", "u64", "u128", "usize",
    ];
    match ty {
        Type::Path(path) if path.qself.is_none() => path
            .path
            .get_ident()
            .is_some_and(|ident| PRIMITIVES.iter().any(|name| ident == name)),
        _ => false,
    }
}
