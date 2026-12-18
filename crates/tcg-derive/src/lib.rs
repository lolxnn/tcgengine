//! `#[derive(Canon)]`: the stable encoding of a type (`tcg_base::Canon`; master plan step 4,
//! `docs/reports/2026-12-02-step-4-record-proposal.md` §2).
//!
//! What a value encodes to depends on what it means, never on how Rust lays it out:
//! - an enum's variant is tagged by its **name** (a `str`: `u32` length, UTF-8 bytes), never its
//!   position, so adding, removing or reordering other variants changes nothing; renaming one
//!   changes its tag (`#[canon(name = "Old")]` keeps the old one). The tag goes through `Sink::tag`
//!   and a struct names itself to `Sink::ty` (which writes nothing), so a sink can read which types
//!   and variants a value is made of;
//! - a struct's fields, or a variant's, are written in declaration order, each by its own `Canon`;
//! - a field marked `#[canon(added)]` (one added after values were hashed) is written only when it
//!   isn't its type's `Default`, as `1u8`, its name, its value; so every value that doesn't use it
//!   encodes as before it existed. Mark a field so when it is added; never remove the mark;
//! - every struct and every variant ends with `0u8`, which keeps the encoding prefix-free however
//!   many added fields appear (and lets a type gain its first added field later).
//!
//! The encoding is `Canon`'s (arch: engine.foundations.canon): fixed little-endian widths, lengths as `u32`.

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Error, Fields, Ident, LitStr, parse_macro_input};

#[proc_macro_derive(Canon, attributes(canon))]
pub fn derive_canon(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) {
        Ok(t) => t.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// What `#[canon(…)]` says on a field or variant.
#[derive(Default)]
struct Attrs {
    added: bool,
    name: Option<String>,
}

fn attrs(list: &[syn::Attribute], on_field: bool) -> Result<Attrs, Error> {
    let mut out = Attrs::default();
    for a in list.iter().filter(|a| a.path().is_ident("canon")) {
        a.parse_nested_meta(|m| {
            if m.path.is_ident("added") && on_field {
                out.added = true;
                Ok(())
            } else if m.path.is_ident("name") {
                out.name = Some(m.value()?.parse::<LitStr>()?.value());
                Ok(())
            } else {
                Err(m.error(if on_field {
                    "expected `added` or `name = \"…\"`"
                } else {
                    "expected `name = \"…\"`"
                }))
            }
        })?;
    }
    Ok(out)
}

/// The pattern binding a struct's or variant's fields, and the statements encoding them.
fn body(fields: &Fields) -> Result<(Tokens, Tokens), Error> {
    let mut names = Vec::new();
    let mut plain = Vec::new();
    let mut added = Vec::new();
    for (i, f) in fields.iter().enumerate() {
        let a = attrs(&f.attrs, true)?;
        let var = match &f.ident {
            Some(id) => id.clone(),
            None => format_ident!("f{}", i),
        };
        names.push((f.ident.clone(), var.clone()));
        if a.added {
            let label = a.name.or_else(|| f.ident.as_ref().map(ToString::to_string)).unwrap_or_else(|| i.to_string());
            let ty = &f.ty;
            added.push(quote! {
                if *#var != <#ty as ::core::default::Default>::default() {
                    s.u8(1);
                    ::tcg_base::Canon::canon(#label, s);
                    ::tcg_base::Canon::canon(#var, s);
                }
            });
        } else {
            if a.name.is_some() {
                return Err(Error::new_spanned(f, "`name` on a field only names an `added` one"));
            }
            plain.push(quote! { ::tcg_base::Canon::canon(#var, s); });
        }
    }
    let pat = match fields {
        Fields::Named(_) => {
            let n = names.iter().map(|(id, _)| id.clone().unwrap());
            quote! { { #(#n),* } }
        }
        Fields::Unnamed(_) => {
            let v = names.iter().map(|(_, v)| v);
            quote! { ( #(#v),* ) }
        }
        Fields::Unit => quote! {},
    };
    let stmts = quote! {
        #(#plain)*
        #(#added)*
        s.u8(0);
    };
    Ok((pat, stmts))
}

fn expand(input: DeriveInput) -> Result<Tokens, Error> {
    let name = &input.ident;
    let mut generics = input.generics.clone();
    for p in generics.type_params_mut() {
        p.bounds.push(syn::parse_quote!(::tcg_base::Canon));
    }
    let (imp, ty, wh) = generics.split_for_impl();
    let code = match &input.data {
        Data::Struct(d) => {
            let (pat, stmts) = body(&d.fields)?;
            let type_name = name.to_string();
            quote! {
                ::tcg_base::Sink::ty(s, #type_name);
                #[allow(unused_variables)]
                let #name #pat = self;
                #stmts
            }
        }
        Data::Enum(d) => {
            let mut arms = Vec::new();
            for v in &d.variants {
                let a = attrs(&v.attrs, false)?;
                let tag = a.name.unwrap_or_else(|| v.ident.to_string());
                let (pat, stmts) = body(&v.fields)?;
                let vi: &Ident = &v.ident;
                arms.push(quote! {
                    #name::#vi #pat => {
                        ::tcg_base::Sink::tag(s, #tag);
                        #stmts
                    }
                });
            }
            if arms.is_empty() {
                quote! { match *self {} }
            } else {
                quote! { match self { #(#arms)* } }
            }
        }
        Data::Union(_) => return Err(Error::new(Span::call_site(), "derive(Canon): unions have no stable encoding")),
    };
    Ok(quote! {
        impl #imp ::tcg_base::Canon for #name #ty #wh {
            fn canon<S: ::tcg_base::Sink>(&self, s: &mut S) {
                #code
            }
        }
    })
}
