use proc_macro2::TokenStream;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Data, DeriveInput, Field, Fields, GenericArgument, PathArguments, Token, Type};

pub fn support() -> TokenStream {
    quote!(::glacex::advanced)
}

pub fn root() -> TokenStream {
    quote!(::glacex)
}

pub fn named_fields(
    input: &DeriveInput,
    derive: &str,
) -> syn::Result<Punctuated<Field, Token![,]>> {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => Ok(fields.named.clone()),
            _ => Err(syn::Error::new_spanned(
                &input.ident,
                format!("#[derive({derive})] needs a struct with named fields"),
            )),
        },
        _ => Err(syn::Error::new_spanned(
            &input.ident,
            format!("#[derive({derive})] only works on structs"),
        )),
    }
}

fn last_segment(ty: &Type) -> Option<&syn::PathSegment> {
    match ty {
        Type::Path(path) if path.qself.is_none() => path.path.segments.last(),
        _ => None,
    }
}

pub fn type_is(ty: &Type, name: &str) -> bool {
    last_segment(ty).is_some_and(|segment| segment.ident == name)
}

pub fn generic_arg<'a>(ty: &'a Type, wrapper: &str) -> Option<&'a Type> {
    let segment = last_segment(ty)?;
    if segment.ident != wrapper {
        return None;
    }
    match &segment.arguments {
        PathArguments::AngleBracketed(args) if args.args.len() == 1 => match &args.args[0] {
            GenericArgument::Type(inner) => Some(inner),
            _ => None,
        },
        _ => None,
    }
}

/// The one field whose type is called `name`. Zero or several is an error.
pub fn field_of_type<'a>(
    fields: &'a Punctuated<Field, Token![,]>,
    name: &str,
    error_for: &syn::Ident,
    help: &str,
) -> syn::Result<&'a Field> {
    let mut found = fields.iter().filter(|field| type_is(&field.ty, name));
    let first = found
        .next()
        .ok_or_else(|| syn::Error::new_spanned(error_for, help))?;
    if let Some(second) = found.next() {
        return Err(syn::Error::new_spanned(
            second,
            format!("only one field of type `{name}` is allowed"),
        ));
    }
    Ok(first)
}
