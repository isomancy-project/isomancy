//! The derive macros of `isomancy-core`, which re-exports them. Use them from there.

use quote::{format_ident, quote};
use syn::{
    parse_macro_input, punctuated::Punctuated, Data, DeriveInput, Field, Fields, Generics, Ident,
    Index, Token, Type,
};

fn shape_mismatch_message(name: &Ident) -> syn::Error {
    syn::Error::new_spanned(
        name,
        "`#[derive(Component)]` needs a tuple struct with at least one field; any other `'static` \
         type is already a component without it",
    )
}

/// Generates the conversions between a tuple struct and its contents.
///
/// A struct with one field converts from and to that field's type. A struct with several
/// fields converts from and to a tuple of them, in order. Generic structs work too.
///
/// The derive is optional: any `'static` type is a component without it.
///
/// The conversions ignore field visibility. Do not derive them for a type whose private
/// fields protect a rule, because anyone could then build it from any contents.
///
/// ```
/// use isomancy_core_derive::Component;
///
/// #[derive(Component)]
/// struct Health(u32);
///
/// #[derive(Component)]
/// struct Label(String, u8);
///
/// let health = Health::from(5);
/// assert_eq!(5, u32::from(health));
///
/// let (text, size) = Label::from(("tree".to_string(), 12)).into();
/// assert_eq!(("tree".to_string(), 12), (text, size));
/// ```
///
/// # Errors
///
/// Only tuple structs with at least one field are supported. Structs with named fields
/// do not compile:
///
/// ```compile_fail
/// use isomancy_core_derive::Component;
///
/// #[derive(Component)]
/// struct Position { x: f32, y: f32 }
/// ```
///
/// Neither does a single field that is just a type parameter, such as `Wrapper<T>(T)`,
/// because Rust does not allow `From<Wrapper<T>>` for any `T`. The same applies to `Box<T>`,
/// which the compiler reports as an "uncovered type parameter".
#[proc_macro_derive(Component)]
pub fn derive_component(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(&input) {
        Ok(ts) => ts.into(),
        Err(msg) => msg.to_compile_error().into(),
    }
}

fn expand(input: &DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let generics = &input.generics;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let name = &input.ident;

    let fields = get_fields(name, &input.data)?;

    check_types(name, fields, generics)?;

    let (param_ids, param_types) = get_params(fields);
    let param_names: Vec<_> = param_ids.iter().map(|i| format_ident!("v{i}")).collect();
    let param_ids: Vec<_> = param_ids.iter().map(|&i| Index::from(i)).collect();
    let ts = quote! {
        #[automatically_derived]
        impl #impl_generics ::std::convert::From<(#(#param_types),*)>
        for #name #ty_generics #where_clause
        {
            fn from((#(#param_names),*): (#(#param_types),*)) -> Self {
                Self(#(#param_names),*)
            }
        }
        #[automatically_derived]
        impl #impl_generics ::std::convert::From<#name #ty_generics>
        for (#(#param_types),*) #where_clause
        {
            fn from(value: #name #ty_generics) -> Self {
                (#(value.#param_ids),*)
            }
        }
    };
    Ok(ts)
}

fn peel(ty: &Type) -> &Type {
    match ty {
        Type::Reference(inner) => peel(&inner.elem),
        Type::Paren(inner) => peel(&inner.elem),
        Type::Group(inner) => peel(&inner.elem),
        _ => ty,
    }
}

fn bare_parameter<'a>(ty: &Type, generics: &'a Generics) -> Option<&'a Ident> {
    let Type::Path(path) = peel(ty) else {
        return None;
    };
    generics
        .type_params()
        .map(|param| &param.ident)
        .find(|ident| path.path.is_ident(*ident))
}

fn check_types(
    name: &Ident,
    fields: &Punctuated<Field, Token![,]>,
    generics: &Generics,
) -> syn::Result<()> {
    if fields.len() != 1 {
        return Ok(());
    }
    let ty = &fields[0].ty;
    if let Some(param) = bare_parameter(ty, generics) {
        let message = format!(
            "Rust does not allow `From<{name}<{param}>>` for a bare type parameter; wrap a \
             concrete type or one that contains the parameter, such as `Vec<{param}>`"
        );
        let err = syn::Error::new_spanned(ty, message);
        return Err(err);
    }
    Ok(())
}

fn get_fields<'a>(
    name: &'a Ident,
    input: &'a Data,
) -> syn::Result<&'a Punctuated<Field, Token![,]>> {
    match &input {
        Data::Struct(data) => match &data.fields {
            Fields::Unnamed(fields) if !fields.unnamed.is_empty() => Ok(&fields.unnamed),
            _ => Err(shape_mismatch_message(name)),
        },
        _ => Err(shape_mismatch_message(name)),
    }
}

fn get_params(fields: &Punctuated<Field, Token![,]>) -> (Vec<usize>, Vec<&Type>) {
    fields
        .iter()
        .enumerate()
        .map(|(i, field)| (i, &field.ty))
        .unzip()
}

#[cfg(test)]
mod tests;
