use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{Expr, ExprLit, FnArg, GenericArgument, ItemFn, Lit, Meta, PathArguments, ReturnType, Token, Type};

#[proc_macro_attribute]
pub fn action(args: TokenStream, item: TokenStream) -> TokenStream {
    expand(Kind::Action, args.into(), item.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

#[proc_macro_attribute]
pub fn query(args: TokenStream, item: TokenStream) -> TokenStream {
    expand(Kind::Query, args.into(), item.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

#[derive(Clone, Copy)]
enum Kind {
    Action,
    Query,
}

struct Args {
    id: String,
    summary: String,
    access: String,
}

fn parse_args(args: TokenStream2) -> syn::Result<Args> {
    let metas = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)?;
    let (mut id, mut summary, mut access) = (None, None, None);
    for meta in metas {
        let Meta::NameValue(nv) = meta else {
            return Err(syn::Error::new_spanned(meta, "expected `key = \"value\"`"));
        };
        let Expr::Lit(ExprLit {
            lit: Lit::Str(value), ..
        }) = &nv.value
        else {
            return Err(syn::Error::new_spanned(&nv.value, "expected a string literal"));
        };
        let slot = if nv.path.is_ident("id") {
            &mut id
        } else if nv.path.is_ident("summary") {
            &mut summary
        } else if nv.path.is_ident("access") {
            &mut access
        } else {
            return Err(syn::Error::new_spanned(
                &nv.path,
                "unknown key, expected id, summary or access",
            ));
        };
        *slot = Some(value.value());
    }
    let missing = |name| syn::Error::new(proc_macro2::Span::call_site(), format!("missing `{name}`"));
    Ok(Args {
        id: id.ok_or_else(|| missing("id"))?,
        summary: summary.ok_or_else(|| missing("summary"))?,
        access: access.ok_or_else(|| missing("access"))?,
    })
}

fn first_generic(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else { return None };
    let PathArguments::AngleBracketed(args) = &path.path.segments.last()?.arguments else {
        return None;
    };
    args.args.iter().find_map(|arg| match arg {
        GenericArgument::Type(t) => Some(t),
        _ => None,
    })
}

fn expand(kind: Kind, args: TokenStream2, item: TokenStream2) -> syn::Result<TokenStream2> {
    let args = parse_args(args)?;
    let func: ItemFn = syn::parse2(item)?;
    let name = &func.sig.ident;

    let input_ty = match func.sig.inputs.iter().nth(1) {
        Some(FnArg::Typed(pat)) => (*pat.ty).clone(),
        _ => {
            return Err(syn::Error::new_spanned(
                &func.sig,
                "expected fn(&State, Input, &Env)",
            ));
        }
    };
    let ReturnType::Type(_, ret) = &func.sig.output else {
        return Err(syn::Error::new_spanned(
            &func.sig,
            "expected a Result return type",
        ));
    };
    let ok_ty =
        first_generic(ret).ok_or_else(|| syn::Error::new_spanned(ret, "expected Result<_, OpError>"))?;
    let output_ty = match kind {
        Kind::Query => ok_ty,
        Kind::Action => first_generic(ok_ty).ok_or_else(|| {
            syn::Error::new_spanned(ok_ty, "an action returns Result<Change<Output>, OpError>")
        })?,
    };

    let access = match args.access.as_str() {
        "read" => quote!(crate::registry::Access::Read),
        "write" => quote!(crate::registry::Access::Write),
        "destroy" => quote!(crate::registry::Access::Destroy),
        "reveal" => quote!(crate::registry::Access::Reveal),
        other => {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                format!("unknown access `{other}`, expected read, write, destroy or reveal"),
            ));
        }
    };
    let (kind_tokens, run) = match kind {
        Kind::Action => (
            quote!(crate::registry::OpKind::Action),
            quote! {
                let change = #name(state, input, env)?;
                crate::registry::Outcome::new(change.effects, &change.output)
            },
        ),
        Kind::Query => (
            quote!(crate::registry::OpKind::Query),
            quote! {
                let output = #name(state, input, env)?;
                crate::registry::Outcome::new(::std::vec::Vec::new(), &output)
            },
        ),
    };
    let (id, summary) = (&args.id, &args.summary);

    Ok(quote! {
        #[allow(clippy::needless_pass_by_value)]
        #func

        pub const SPEC: crate::registry::OpSpec = crate::registry::OpSpec {
            id: #id,
            summary: #summary,
            kind: #kind_tokens,
            access: #access,
            input_schema: || ::schemars::schema_for!(#input_ty),
            output_schema: || ::schemars::schema_for!(#output_ty),
            call: |state, input, env| {
                let input: #input_ty = crate::registry::decode_input(input)?;
                #run
            },
        };
    })
}
