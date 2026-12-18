use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{DeriveInput, Type};

use crate::util::{field_of_type, generic_arg, named_fields, support};

const MAX_FIELDS: usize = 32;

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let fields = named_fields(&input, "Style")?;
    let support = support();
    let mask = field_of_type(
        &fields,
        "StyleMask",
        &input.ident,
        "#[derive(Style)] needs a field of type `StyleMask`, for example `set: StyleMask`",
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
            return Err(syn::Error::new(
                field.ty.span(),
                "style fields must be `Stateful<T>`",
            ));
        };
        let bit = count as u32;
        count += 1;
        builders.push(quote! {
            pub fn #name(
                mut self,
                value: impl ::core::convert::Into<#support::Stateful<#inner>>,
            ) -> Self {
                self.#name = value.into();
                self.#mask_name.insert(#bit);
                self
            }
        });
        merges.push(quote! {
            #name: if self.#mask_name.contains(#bit) {
                let mut value = self.#name;
                if value.disabled.is_none() {
                    value.disabled = base.#name.disabled;
                }
                value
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
            /// The theme's look. Setting a field replaces just that field.
            pub fn new() -> Self {
                // The values are placeholders: nothing is marked as set, so `merge_onto`
                // takes every field from the real theme at paint time.
                let mut style = Self::from_theme(#support::Theme::default());
                style.#mask_name = #support::StyleMask::NONE;
                style
            }

            #(#builders)*

            #[allow(dead_code)]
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
