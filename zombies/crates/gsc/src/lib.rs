mod catalog;
mod compiler;
mod error;
mod ir;
pub mod ops;
mod program;
mod source;
mod value;

pub use catalog::{Builtin, Catalog, Namespace, Owner};
pub use error::{Fault, Location};
pub use ir::{Binary, Callee, Function, Global, IR_VERSION, Op, Unary};
pub use program::{ModuleIdentity, Program, Realm, Site};
pub use source::{FileSources, SourceOrigin, SourceResolver, decode_source, normalize_module};
pub use value::{ArrayKey, ScriptString, Value};

#[cfg(test)]
mod tests {
    use super::*;

    fn built(source: &str) -> Result<Program, Fault> {
        let sources = std::collections::BTreeMap::from([("a".to_owned(), source.to_owned())]);
        let catalog = Catalog::from_list(asset_core::FamilyId::T5, &[]);
        crate::compiler::compile(&sources, &["a"], &catalog)
    }

    #[test]
    fn a_target_in_parentheses_is_assigned() {
        let plain = built("f(a){ a[0].handle.angles = (0, 1, 0); }").unwrap();
        let wrapped = built("f(a){ (a[0].handle).angles = (0, 1, 0); }").unwrap();
        let code = |program: &Program| {
            let ops = program.functions[0].code.iter().map(|(_, op)| op.clone());
            format!("{:?}", ops.collect::<Vec<_>>())
        };
        assert_eq!(code(&plain), code(&wrapped));
    }

    #[test]
    fn every_unknown_name_is_reported() {
        let fault = built("f(){ one(); two(); one(); }")
            .unwrap_err()
            .to_string();
        assert!(
            fault.contains("one") && fault.contains("two (a:1)"),
            "{fault}"
        );
        assert_eq!(fault.matches("builtin one").count(), 1);
    }
}
