//! The derive macros of `isomancy-core`, which re-exports them. Use them from there.

use quote::{format_ident, quote, quote_spanned};
use syn::{
    parse_macro_input, punctuated::Punctuated, spanned::Spanned, Data, DeriveInput, Field, Fields,
    Generics, Ident, Index, Token, Type,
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
/// fields protect a rule, because anyone could then build it from any contents or change them.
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
/// # Borrowing a field
///
/// A struct with one field also implements `AsRef` and `AsMut` for it. With several fields,
/// mark each field to borrow with `#[as_ref]`, which generates both traits:
///
/// ```
/// use isomancy_core_derive::Component;
///
/// #[derive(Component)]
/// struct Label(#[as_ref] String, u8);
///
/// let mut label = Label("tree".to_string(), 12);
/// let text: &mut String = label.as_mut();
/// text.push('s');
///
/// let text: &String = label.as_ref();
/// assert_eq!("trees", text);
/// ```
///
/// Unmarked fields are not borrowed:
///
/// ```compile_fail,E0599
/// use isomancy_core_derive::Component;
///
/// #[derive(Component)]
/// struct Label(String, u8);
///
/// let label = Label("tree".to_string(), 12);
/// let text: &String = label.as_ref();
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
///
/// Marked fields must have different types. Two aliases of one type are the same type:
///
/// ```compile_fail,E0119
/// use isomancy_core_derive::Component;
///
/// type Width = f32;
/// type Height = f32;
///
/// #[derive(Component)]
/// struct Size(#[as_ref] Width, #[as_ref] Height);
/// ```
#[proc_macro_derive(Component, attributes(as_ref))]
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
    let from = quote! {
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

    let borrow_impls = |(id, ty): &(Index, &Type)| {
        quote_spanned! {
            ty.span() =>
            #[automatically_derived]
            impl #impl_generics ::std::convert::AsRef<#ty>
            for #name #ty_generics #where_clause
            {
                fn as_ref(&self) -> &#ty {
                    &self.#id
                }
            }
            #[automatically_derived]
            impl #impl_generics ::std::convert::AsMut<#ty>
            for #name #ty_generics #where_clause
            {
                fn as_mut(&mut self) -> &mut #ty {
                    &mut self.#id
                }
            }
        }
    };
    let borrows: Vec<_> = as_ref_types(fields)?.iter().map(borrow_impls).collect();

    let ts = quote! {
        #from
        #(#borrows)*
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

fn is_marked(field: &Field) -> syn::Result<bool> {
    let mut markers = field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("as_ref"));

    let Some(marker) = markers.next() else {
        return Ok(false);
    };
    marker
        .meta
        .require_path_only()
        .map_err(|_| syn::Error::new_spanned(marker, "`#[as_ref]` takes no arguments"))?;

    if let Some(repeated) = markers.next() {
        let message = "`#[as_ref]` is already set on this field";
        return Err(syn::Error::new_spanned(repeated, message));
    }
    Ok(true)
}

fn as_ref_types(fields: &Punctuated<Field, Token![,]>) -> syn::Result<Vec<(Index, &Type)>> {
    let mut hits = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        if is_marked(field)? || fields.len() == 1 {
            hits.push((Index::from(i), &field.ty));
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests;
