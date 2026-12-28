//! Les tables du schéma v4, telles que `schema-v4.sql` les crée.
//!
//! Tenu à la main : `diesel print-schema` perdrait les noms choisis ici, et le schéma ne bouge pas
//! tant que la version Node.js doit pouvoir rouvrir la base.

diesel::table! {
    machines (id) {
        id -> Text,
        #[sql_name = "createdAt"]
        cree -> BigInt,
        data -> Text,
    }
}

diesel::table! {
    props (machine, name) {
        machine -> Text,
        name -> Text,
        at -> BigInt,
        kind -> Nullable<Text>,
        data -> Text,
    }
}

diesel::table! {
    bean_systems (machine, idx) {
        machine -> Text,
        idx -> BigInt,
        at -> BigInt,
        data -> Text,
    }
}

diesel::table! {
    stats (machine, id) {
        machine -> Text,
        id -> BigInt,
        value -> BigInt,
        at -> BigInt,
    }
}

diesel::table! {
    recipes (machine, id) {
        machine -> Text,
        id -> Text,
        #[sql_name = "updatedAt"]
        at -> BigInt,
        data -> Text,
    }
}

diesel::table! {
    meta (machine, key) {
        machine -> Text,
        key -> Text,
        value -> Text,
        at -> BigInt,
    }
}

diesel::table! {
    settings (key) {
        key -> Text,
        value -> Text,
        at -> BigInt,
    }
}

diesel::table! {
    bean_images (machine, id) {
        machine -> Text,
        id -> Text,
        mime -> Text,
        bytes -> Binary,
        at -> BigInt,
    }
}

diesel::table! {
    mcp_tokens (id) {
        id -> BigInt,
        name -> Text,
        token_hash -> Text,
        scopes -> Text,
        created_at -> BigInt,
        last_used_at -> Nullable<BigInt>,
        revoked_at -> Nullable<BigInt>,
    }
}
