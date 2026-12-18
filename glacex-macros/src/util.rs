use proc_macro2::TokenStream;
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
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
    let found = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => return Ok(fields.named.clone()),
            Fields::Unnamed(_) => "a tuple struct",
            Fields::Unit => "a unit struct",
        },
        Data::Enum(_) => "an enum",
        Data::Union(_) => "a union",
    };
    Err(syn::Error::new_spanned(
        &input.ident,
        format!("#[derive({derive})] needs a struct with named fields, found {found}"),
    ))
}

pub fn wrong_type(field: &Field, rule: &str) -> syn::Error {
    syn::Error::new(
        field.ty.span(),
        format!("{rule}, found `{}`", type_to_string(&field.ty)),
    )
}

pub fn unknown_key(meta: &ParseNestedMeta, attribute: &str, valid_keys: &str) -> syn::Error {
    let path = &meta.path;
    let key = quote!(#path).to_string().replace(' ', "");
    meta.error(format!(
        "`{attribute}` keys must be one of: {valid_keys}, found `{key}`"
    ))
}

pub fn type_to_string(ty: &Type) -> String {
    quote!(#ty).to_string().replace(' ', "")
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

pub fn field_of_type<'a>(
    fields: &'a Punctuated<Field, Token![,]>,
    name: &str,
    derive: &str,
    example: &str,
    error_for: &syn::Ident,
) -> syn::Result<&'a Field> {
    let found: Vec<&Field> = fields
        .iter()
        .filter(|field| type_is(&field.ty, name))
        .collect();
    let rule = format!(
        "#[derive({derive})] needs exactly one field of type `{name}`, for example `{example}`"
    );
    match found.as_slice() {
        [only] => Ok(only),
        [] => Err(syn::Error::new_spanned(
            error_for,
            format!("{rule}, found none"),
        )),
        [_, second, ..] => Err(syn::Error::new_spanned(
            second,
            format!("{rule}, found {}", found.len()),
        )),
    }
}
