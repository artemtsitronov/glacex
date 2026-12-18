use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Type};

use crate::util::{field_of_type, generic_arg, named_fields, root, support, wrong_type};

const MAX_FIELDS: usize = 32;

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let fields = named_fields(&input, "Style")?;
    let support = support();
    let root = root();
    let mask = field_of_type(
        &fields,
        "StyleMask",
        "Style",
        "set: StyleMask",
        &input.ident,
    )?;
    let mask_name = mask.ident.as_ref().expect("named field");

    let mut builders = Vec::new();
    let mut merges = Vec::new();
    let mut count = 0usize;
    for field in &fields {
        let name = field.ident.as_ref().expect("named field");
        if name == mask_name {
            continue;
        }
        let Some(inner) = stateful_inner(&field.ty) else {
            return Err(wrong_type(
                field,
                &format!("style field `{name}` must be `Stateful<..>`"),
            ));
        };
        let bit = count as u32;
        count += 1;
        builders.push(quote! {
            pub fn #name(
                mut self,
                value: impl ::core::convert::Into<#root::Stateful<#inner>>,
            ) -> Self {
                self.#name = value.into();
                #support::derive_support::insert_style_bit(&mut self.#mask_name, #bit);
                self
            }
        });
        merges.push(quote! {
            #name: if #support::derive_support::style_bit_is_set(self.#mask_name, #bit) {
                #support::derive_support::or_disabled_from(self.#name, base.#name)
            } else {
                base.#name
            }
        });
    }
    if count > MAX_FIELDS {
        return Err(syn::Error::new_spanned(
            &input.ident,
            format!("a style can have at most {MAX_FIELDS} fields, found {count}"),
        ));
    }

    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #name #type_generics #where_clause {
            pub fn new() -> Self {
                let mut style = Self::from_theme(#root::Theme::default());
                style.#mask_name = #support::StyleMask::NONE;
                style
            }

            #(#builders)*

            pub(crate) fn merge_onto(self, base: Self) -> Self {
                Self {
                    #(#merges,)*
                    #mask_name: self.#mask_name,
                }
            }
        }

        impl #impl_generics ::core::default::Default for #name #type_generics #where_clause {
            fn default() -> Self {
                Self::new()
            }
        }
    })
}

fn stateful_inner(ty: &Type) -> Option<&Type> {
    generic_arg(ty, "Stateful")
}
