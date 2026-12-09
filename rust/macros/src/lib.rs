//! The derive macros of [laravel-cabinet](https://docs.rs/laravel-cabinet). Use them through the
//! `cabinet` crate: `#[derive(cabinet::Variants)]`, `#[derive(cabinet::Folders)]`, and
//! `#[derive(cabinet::References)]`.

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Expr, Fields, Ident, LitStr, Token, parse_macro_input};

/// Derives `cabinet::Variants` for a fieldless enum of image variants.
///
/// ```ignore
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::Variants)]
/// pub enum Variant {
///     #[variant(cover(320, 320), format = Webp)]
///     Thumb,
///     #[variant(contain(1200, 1200), format = Webp, quality = 80)]
///     Card,
///     #[variant(width(1920), name = "full")]
///     Large,
/// }
/// ```
///
/// Sizes: `cover(w, h)`, `contain(w, h)`, `fill(w, h)`, `width(w)`, `height(h)`. Options:
/// `format = Webp | Jpeg | Png | Avif`, `quality = 1..=100`, `name = "…"` (default: the variant's
/// name in snake case). A variant without `#[variant]` keeps the original's size and format.
#[proc_macro_derive(Variants, attributes(variant))]
pub fn derive_variants(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    variants(&input).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Derives `cabinet::Folders` for a fieldless enum of fixed folders.
///
/// ```ignore
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::Folders)]
/// pub enum ContactFolder {
///     #[folder("images", accepts = [Image], variants = [Variant::Thumb, Variant::Card])]
///     Images,
///     #[folder("documents", label = "Contracts & letters", accepts = [Pdf, Document], max_megabytes = 20)]
///     Documents,
///     #[folder("videos", accepts = [Video], sources = [Disk, YouTube])]
///     Videos,
///     #[folder("avatar", accepts = [Image], single)]
///     Avatar,
///     #[folder("contracts", disk = "private", validate = crate::rules::signed_pdf)]
///     Contracts,
/// }
/// ```
///
/// The first string is the folder's name in paths (default: the variant's name in snake case).
/// `label` is the name the browser shows (default: the path name, capitalized). `accepts` lists
/// `cabinet::Kind`s, `sources` lists types that implement `cabinet::sources::Source`, `variants`
/// lists values of the app's `Variants` enum, `max_megabytes` limits files, and `single` keeps one
/// entry at most. `disk` names the disk for new files, and `validate` names a
/// `fn(&cabinet::Candidate<'_>) -> Result<(), String>` that runs after the rules.
#[proc_macro_derive(Folders, attributes(folder))]
pub fn derive_folders(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    folders(&input).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Derives `cabinet::references::References` for a fieldless enum of roles.
///
/// ```ignore
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::References)]
/// pub enum ListingRef {
///     #[reference("cover", one, accepts = [Image])]
///     Cover,
///     #[reference("gallery", accepts = [Image], max = 20, max_megabytes = 10)]
///     Gallery,
///     #[reference("contract", one, accepts = [Pdf], sources = [Disk], on_delete = Restrict)]
///     Contract,
/// }
/// ```
///
/// The first string is the role's name in the database (default: the variant's name in snake
/// case). `one` holds one entry, and `many` (the default) an ordered list. `accepts`, `sources`,
/// and `max_megabytes` work as in folders. `max` limits a list, and `on_delete` is `Detach` (the
/// default) or `Restrict`.
#[proc_macro_derive(References, attributes(reference))]
pub fn derive_references(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    references(&input).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// One item in `#[variant(..)]`, `#[folder(..)]`, or `#[reference(..)]`.
enum Item {
    Literal(LitStr),
    Call(Ident, Punctuated<Expr, Token![,]>),
    Assign(Ident, Expr),
    Flag(Ident),
}

impl Parse for Item {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        if input.peek(LitStr) {
            return Ok(Self::Literal(input.parse()?));
        }
        let name: Ident = input.parse()?;
        if input.peek(syn::token::Paren) {
            let content;
            syn::parenthesized!(content in input);
            return Ok(Self::Call(name, content.parse_terminated(Expr::parse, Token![,])?));
        }
        if input.peek(Token![=]) {
            input.parse::<Token![=]>()?;
            return Ok(Self::Assign(name, input.parse()?));
        }
        Ok(Self::Flag(name))
    }
}

fn items(attrs: &[syn::Attribute], name: &str) -> syn::Result<Vec<Item>> {
    let mut items = Vec::new();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident(name)) {
        let parsed = attr.parse_args_with(Punctuated::<Item, Token![,]>::parse_terminated)?;
        items.extend(parsed);
    }
    Ok(items)
}

fn unit_variants(input: &DeriveInput, derive: &str) -> syn::Result<Vec<syn::Variant>> {
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new(
            Span::call_site(),
            format!("`{derive}` needs a fieldless enum"),
        ));
    };
    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(syn::Error::new(
                variant.span(),
                format!("`{derive}` needs variants without fields"),
            ));
        }
    }
    Ok(data.variants.iter().cloned().collect())
}

fn variants(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let ident = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let variants = unit_variants(input, "Variants")?;
    let mut idents = Vec::new();
    let mut names = Vec::new();
    let mut specs = Vec::new();
    for variant in &variants {
        let mut name = LitStr::new(&snake_case(&variant.ident.to_string()), variant.ident.span());
        let mut size: Option<TokenStream2> = None;
        let mut options = Vec::new();
        for item in items(&variant.attrs, "variant")? {
            match item {
                Item::Call(call, args) => {
                    let args: Vec<&Expr> = args.iter().collect();
                    let call_name = call.to_string();
                    let expected = match call_name.as_str() {
                        "cover" | "contain" | "fill" => 2,
                        "width" | "height" => 1,
                        _ => {
                            return Err(syn::Error::new(
                                call.span(),
                                "expected `cover(w, h)`, `contain(w, h)`, `fill(w, h)`, `width(w)`, or `height(h)`",
                            ));
                        }
                    };
                    if args.len() != expected {
                        return Err(syn::Error::new(
                            call.span(),
                            format!("`{call_name}` takes {expected} sizes"),
                        ));
                    }
                    if size.is_some() {
                        return Err(syn::Error::new(call.span(), "a variant has one size"));
                    }
                    size = Some(quote_spanned!(call.span()=> ::cabinet::Spec::#call(#(#args),*)));
                }
                Item::Assign(key, value) => match key.to_string().as_str() {
                    "format" => {
                        let format = expect_ident(&value, "a format: `Webp`, `Jpeg`, `Png`, or `Avif`")?;
                        if !["Webp", "Jpeg", "Png", "Avif"].contains(&format.to_string().as_str()) {
                            return Err(syn::Error::new(
                                format.span(),
                                "expected `Webp`, `Jpeg`, `Png`, or `Avif`",
                            ));
                        }
                        options.push(quote!(.format(::cabinet::Format::#format)));
                    }
                    "quality" => options.push(quote!(.quality(#value))),
                    "name" => name = expect_str(&value, "a name in quotes")?,
                    _ => return Err(syn::Error::new(key.span(), "expected `format`, `quality`, or `name`")),
                },
                Item::Literal(literal) => return Err(syn::Error::new(literal.span(), "use `name = \"…\"`")),
                Item::Flag(flag) => return Err(syn::Error::new(flag.span(), "expected a size or an option")),
            }
        }
        let size = size.unwrap_or_else(|| quote!(::cabinet::Spec::original()));
        idents.push(&variant.ident);
        names.push(name);
        specs.push(quote!(#size #(#options)*));
    }
    check_unique(&names)?;
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::cabinet::Variants for #ident #type_generics #where_clause {
            fn all() -> &'static [Self] {
                &[#(Self::#idents),*]
            }

            fn name(self) -> &'static str {
                match self {
                    #(Self::#idents => #names,)*
                }
            }

            fn spec(self) -> ::cabinet::Spec {
                match self {
                    #(Self::#idents => #specs,)*
                }
            }
        }
    })
}

#[expect(clippy::too_many_lines, reason = "one match over the options of `#[folder]`")]
fn folders(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let ident = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let variants = unit_variants(input, "Folders")?;
    let mut idents = Vec::new();
    let mut segments = Vec::new();
    let mut labels = Vec::new();
    let mut rules = Vec::new();
    let mut disks = Vec::new();
    let mut validators = Vec::new();
    for variant in &variants {
        let mut segment = LitStr::new(&snake_case(&variant.ident.to_string()), variant.ident.span());
        let mut label: Option<LitStr> = None;
        let mut parts = Vec::new();
        let mut disk = quote!(::core::option::Option::None);
        let mut validate = quote!(::core::option::Option::None);
        for item in items(&variant.attrs, "folder")? {
            match item {
                Item::Literal(literal) => segment = literal,
                Item::Assign(key, value) => match key.to_string().as_str() {
                    "label" => label = Some(expect_str(&value, "a label in quotes")?),
                    "accepts" => {
                        for kind in list(&value) {
                            let kind = expect_ident(kind, "a kind, such as `Image`")?;
                            parts.push(quote!(.accepts([::cabinet::Kind::#kind])));
                        }
                    }
                    "sources" => {
                        for source in list(&value) {
                            parts.push(quote_spanned!(source.span()=> .source::<#source>()));
                        }
                    }
                    "variants" => {
                        for variant in list(&value) {
                            parts.push(quote_spanned!(variant.span()=> .variant(#variant)));
                        }
                    }
                    "max_megabytes" => parts.push(quote!(.max_megabytes(#value))),
                    "disk" => {
                        let disk_name = expect_str(&value, "a disk name in quotes")?;
                        disk = quote!(::core::option::Option::Some(#disk_name));
                    }
                    "validate" => {
                        validate = quote_spanned!(value.span()=>
                            ::core::option::Option::Some(#value as ::cabinet::Validator));
                    }
                    _ => {
                        return Err(syn::Error::new(
                            key.span(),
                            "expected `label`, `accepts`, `sources`, `variants`, `max_megabytes`, `disk`, or `validate`",
                        ));
                    }
                },
                Item::Flag(flag) if flag == "single" => parts.push(quote!(.single())),
                Item::Flag(flag) => return Err(syn::Error::new(flag.span(), "expected `single`")),
                Item::Call(call, _) => return Err(syn::Error::new(call.span(), "expected `key = value`")),
            }
        }
        if segment.value().is_empty() || segment.value().contains(['/', '\\']) || segment.value() == ".." {
            return Err(syn::Error::new(
                segment.span(),
                "a folder name is one segment, without slashes",
            ));
        }
        let label = label.unwrap_or_else(|| LitStr::new(&title_case(&segment.value()), segment.span()));
        idents.push(&variant.ident);
        segments.push(segment);
        labels.push(label);
        rules.push(quote!(::cabinet::Rules::new() #(#parts)*));
        disks.push(disk);
        validators.push(validate);
    }
    check_unique(&segments)?;
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::cabinet::Folders for #ident #type_generics #where_clause {
            fn all() -> &'static [Self] {
                &[#(Self::#idents),*]
            }

            fn segment(self) -> &'static str {
                match self {
                    #(Self::#idents => #segments,)*
                }
            }

            fn label(self) -> &'static str {
                match self {
                    #(Self::#idents => #labels,)*
                }
            }

            fn rules(self) -> ::cabinet::Rules {
                match self {
                    #(Self::#idents => #rules,)*
                }
            }

            fn disk(self) -> ::core::option::Option<&'static str> {
                match self {
                    #(Self::#idents => #disks,)*
                }
            }

            fn validate(self) -> ::core::option::Option<::cabinet::Validator> {
                match self {
                    #(Self::#idents => #validators,)*
                }
            }
        }
    })
}

fn references(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let ident = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let variants = unit_variants(input, "References")?;
    let mut idents = Vec::new();
    let mut names = Vec::new();
    let mut roles = Vec::new();
    for variant in &variants {
        let mut name = LitStr::new(&snake_case(&variant.ident.to_string()), variant.ident.span());
        let mut start = quote!(::cabinet::Role::many());
        let mut parts = Vec::new();
        for item in items(&variant.attrs, "reference")? {
            match item {
                Item::Literal(literal) => name = literal,
                Item::Flag(flag) if flag == "one" => start = quote!(::cabinet::Role::one()),
                Item::Flag(flag) if flag == "many" => start = quote!(::cabinet::Role::many()),
                Item::Flag(flag) => return Err(syn::Error::new(flag.span(), "expected `one` or `many`")),
                Item::Assign(key, value) => match key.to_string().as_str() {
                    "accepts" => {
                        for kind in list(&value) {
                            let kind = expect_ident(kind, "a kind, such as `Image`")?;
                            parts.push(quote!(.accepts([::cabinet::Kind::#kind])));
                        }
                    }
                    "sources" => {
                        for source in list(&value) {
                            parts.push(quote_spanned!(source.span()=> .source::<#source>()));
                        }
                    }
                    "max_megabytes" => parts.push(quote!(.max_megabytes(#value))),
                    "max" => parts.push(quote!(.max(#value))),
                    "on_delete" => {
                        let on_delete = expect_ident(&value, "`Detach` or `Restrict`")?;
                        if !["Detach", "Restrict"].contains(&on_delete.to_string().as_str()) {
                            return Err(syn::Error::new(on_delete.span(), "expected `Detach` or `Restrict`"));
                        }
                        parts.push(quote!(.on_delete(::cabinet::OnDelete::#on_delete)));
                    }
                    _ => {
                        return Err(syn::Error::new(
                            key.span(),
                            "expected `accepts`, `sources`, `max_megabytes`, `max`, or `on_delete`",
                        ));
                    }
                },
                Item::Call(call, _) => return Err(syn::Error::new(call.span(), "expected `key = value`")),
            }
        }
        let value = name.value();
        if value.is_empty() || value.len() > 64 {
            return Err(syn::Error::new(name.span(), "a role name has 1 to 64 bytes"));
        }
        idents.push(&variant.ident);
        names.push(name);
        roles.push(quote!(#start #(#parts)*));
    }
    check_unique(&names)?;
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::cabinet::references::References for #ident #type_generics #where_clause {
            fn all() -> &'static [Self] {
                &[#(Self::#idents),*]
            }

            fn name(self) -> &'static str {
                match self {
                    #(Self::#idents => #names,)*
                }
            }

            fn role(self) -> ::cabinet::Role {
                match self {
                    #(Self::#idents => #roles,)*
                }
            }
        }
    })
}

fn list(value: &Expr) -> Vec<&Expr> {
    match value {
        Expr::Array(array) => array.elems.iter().collect(),
        other => vec![other],
    }
}

fn expect_ident<'a>(value: &'a Expr, what: &str) -> syn::Result<&'a Ident> {
    match value {
        Expr::Path(path) if path.path.get_ident().is_some() => {
            Ok(path.path.get_ident().unwrap_or_else(|| unreachable!()))
        }
        other => Err(syn::Error::new(other.span(), format!("expected {what}"))),
    }
}

fn expect_str(value: &Expr, what: &str) -> syn::Result<LitStr> {
    match value {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(literal),
            ..
        }) => Ok(literal.clone()),
        other => Err(syn::Error::new(other.span(), format!("expected {what}"))),
    }
}

fn check_unique(names: &[LitStr]) -> syn::Result<()> {
    for (index, name) in names.iter().enumerate() {
        if names[..index].iter().any(|earlier| earlier.value() == name.value()) {
            return Err(syn::Error::new(
                name.span(),
                format!("two variants are named `{}`", name.value()),
            ));
        }
    }
    Ok(())
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (index, c) in name.chars().enumerate() {
        if c.is_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn title_case(segment: &str) -> String {
    let words = segment.replace(['-', '_'], " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::parse_quote;

    fn variant_error(source: &str) -> String {
        let input: DeriveInput = syn::parse_str(source).unwrap_or_else(|error| panic!("{source}: {error}"));
        variants(&input).expect_err("the macro accepts it").to_string()
    }

    fn folder_error(source: &str) -> String {
        let input: DeriveInput = syn::parse_str(source).unwrap_or_else(|error| panic!("{source}: {error}"));
        folders(&input).expect_err("the macro accepts it").to_string()
    }

    fn reference_error(source: &str) -> String {
        let input: DeriveInput = syn::parse_str(source).unwrap_or_else(|error| panic!("{source}: {error}"));
        references(&input).expect_err("the macro accepts it").to_string()
    }

    #[test]
    fn a_derive_needs_a_fieldless_enum() {
        for (message, error) in [
            (
                "fieldless enum",
                variants(&parse_quote! { struct Thing; }).unwrap_err().to_string(),
            ),
            (
                "fieldless enum",
                folders(&parse_quote! { struct Thing; }).unwrap_err().to_string(),
            ),
            (
                "fieldless enum",
                references(&parse_quote! { struct Thing; }).unwrap_err().to_string(),
            ),
        ] {
            assert!(error.contains(message), "{error}");
        }
        let error = variants(&parse_quote! { enum Thing { A(u8) } })
            .unwrap_err()
            .to_string();
        assert!(error.contains("without fields"), "{error}");
    }

    #[test]
    fn variant_options_are_checked() {
        for (source, expected) in [
            ("enum V { #[variant(crop(1, 2))] A }", "expected `cover"),
            ("enum V { #[variant(cover(1))] A }", "takes 2 sizes"),
            ("enum V { #[variant(cover(1, 2), width(3))] A }", "one size"),
            ("enum V { #[variant(format = 1)] A }", "a format"),
            ("enum V { #[variant(format = Bmp)] A }", "expected `Webp`"),
            ("enum V { #[variant(\"a\")] A }", "use `name"),
            ("enum V { #[variant(single)] A }", "expected a size or an option"),
            ("enum V { #[variant(nope = 2)] A }", "expected `format`"),
            (
                "enum V { #[variant(name = \"a\")] A, #[variant(name = \"a\")] B }",
                "two variants are named `a`",
            ),
        ] {
            let error = variant_error(source);
            assert!(error.contains(expected), "{source}: {error}");
        }
        let expanded = variants(&parse_quote! {
            enum V {
                #[variant(cover(1, 2), format = Webp, quality = 80, name = "small")]
                Small,
                #[variant()]
                Original,
            }
        })
        .unwrap();
        assert!(expanded.to_string().contains("Spec :: cover (1 , 2)"));
    }

    #[test]
    fn folder_options_are_checked() {
        for (source, expected) in [
            ("enum F { #[folder(\"a/b\")] A }", "one segment"),
            ("enum F { #[folder(\"..\")] A }", "one segment"),
            ("enum F { #[folder(nope = 2)] A }", "expected `label`"),
            ("enum F { #[folder(fast)] A }", "expected `single`"),
            ("enum F { #[folder(fast())] A }", "expected `key = value`"),
            ("enum F { #[folder(label = 1)] A }", "a label in quotes"),
            ("enum F { #[folder(accepts = 1)] A }", "a kind"),
            ("enum F { #[folder(disk = 1)] A }", "a disk name in quotes"),
            (
                "enum F { #[folder(\"a\")] A, #[folder(\"a\")] B }",
                "two variants are named `a`",
            ),
        ] {
            let error = folder_error(source);
            assert!(error.contains(expected), "{source}: {error}");
        }
        let expanded = folders(&parse_quote! {
            enum F {
                #[folder("contracts", label = "Contracts", accepts = Image, sources = Disk, variants = V, max_megabytes = 2, disk = "s3", validate = check, single)]
                Contracts,
            }
        })
        .unwrap();
        assert!(expanded.to_string().contains("Some (\"s3\")"));
    }

    #[test]
    fn reference_options_are_checked() {
        for (source, expected) in [
            ("enum R { #[reference(other)] A }", "expected `one` or `many`"),
            ("enum R { #[reference(one())] A }", "expected `key = value`"),
            ("enum R { #[reference(nope = 1)] A }", "expected `accepts`"),
            ("enum R { #[reference(on_delete = Nope)] A }", "expected `Detach`"),
            ("enum R { #[reference(\"\")] A }", "1 to 64 bytes"),
            (
                "enum R { #[reference(\"a\")] A, #[reference(\"a\")] B }",
                "two variants are named `a`",
            ),
        ] {
            let error = reference_error(source);
            assert!(error.contains(expected), "{source}: {error}");
        }
        let expanded = references(&parse_quote! {
            enum R {
                #[reference("cover", one, accepts = [Image], sources = Disk, max_megabytes = 2, max = 3, on_delete = Restrict)]
                Cover,
                #[reference("gallery", many)]
                Gallery,
            }
        })
        .unwrap();
        assert!(expanded.to_string().contains("Role :: one ()"));
    }
}
