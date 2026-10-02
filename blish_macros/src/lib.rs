use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Expr, ItemEnum};

#[proc_macro_attribute]
pub fn bitflags(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as ItemEnum);

    let enum_name = &input.ident;
    let vis = &input.vis;
    let attrs = &input.attrs;
    let generics = &input.generics;

    let mut plain_variants = Vec::new();
    let mut combo_consts = Vec::new();

    for variant in &input.variants {
        match &variant.discriminant {
            None => plain_variants.push(variant.clone()),
            Some((_, expr)) => {
                if matches!(expr, Expr::Lit(_)) {
                    plain_variants.push(variant.clone());
                } else {
                    let const_name = &variant.ident;
                    combo_consts.push(quote! {
                        #[allow(non_upper_case_globals)]
                        pub const #const_name: ::enumflags2::BitFlags<#enum_name> = ::enumflags2::make_bitflags!(#enum_name::{ #expr });
                    });
                }
            }
        }
    }

    quote! {
        #(#attrs)*
        #[::enumflags2::bitflags]
        #vis enum #enum_name #generics {
            #(#plain_variants),*
        }

        impl #enum_name {
            #(#combo_consts)*
        }
    }
        .into()
}