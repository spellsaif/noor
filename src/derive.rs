use crate::ast::{EnumDef, Program, StructDef, TypeRef, TypeRefKind};
use crate::{lexer, parser};

fn is_primitive_copy(ty: &TypeRef) -> bool {
    matches!(
        &ty.kind,
        TypeRefKind::Named { name, args }
            if args.is_empty()
                && matches!(
                    name.as_str(),
                    "Int"
                        | "Float"
                        | "Bool"
                        | "Int8"
                        | "Int16"
                        | "Int32"
                        | "Int64"
                        | "UInt8"
                        | "UInt16"
                        | "UInt32"
                        | "UInt64"
                        | "Float32"
                        | "Float64"
                        | "Ptr"
                )
    )
}

fn is_string(ty: &TypeRef) -> bool {
    matches!(
        &ty.kind,
        TypeRefKind::Named { name, args } if args.is_empty() && name == "String"
    )
}

fn is_eq_primitive(ty: &TypeRef) -> bool {
    is_primitive_copy(ty) || is_string(ty)
}

fn format_type_ref(ty: &TypeRef) -> String {
    match &ty.kind {
        TypeRefKind::Named { name, args } if args.is_empty() => name.clone(),
        TypeRefKind::Named { name, args } => {
            let inner = args
                .iter()
                .map(format_type_ref)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{name}<{inner}>")
        }
        TypeRefKind::Callback { .. } => "Int".to_string(),
        TypeRefKind::DynTrait { name, .. } => format!("dyn {name}"),
    }
}

fn generate_struct_impl(s: &StructDef, derive: &str) -> Result<String, String> {
    let name = &s.name;
    let mut methods = String::new();
    match derive {
        "Eq" => {
            methods.push_str(&format!("    fun eq(in self, in other: {name}) Bool {{\n"));
            if s.fields.is_empty() {
                methods.push_str("        return true;\n");
            } else {
                let checks: Vec<String> = s
                    .fields
                    .iter()
                    .map(|f| {
                        if is_eq_primitive(&f.ty) {
                            format!("(self.{0} == other.{0})", f.name)
                        } else {
                            format!("self.{0}.eq(other.{0})", f.name)
                        }
                    })
                    .collect();
                methods.push_str(&format!("        return {};\n", checks.join(" && ")));
            }
            methods.push_str("    }\n");
        }
        "Clone" => {
            methods.push_str(&format!("    fun clone(in self) {name} {{\n"));
            if s.fields.is_empty() {
                methods.push_str(&format!("        return {name} {{}};\n"));
            } else {
                let inits: Vec<String> = s
                    .fields
                    .iter()
                    .map(|f| {
                        if is_primitive_copy(&f.ty) {
                            format!("{0}: self.{0}", f.name)
                        } else {
                            format!("{0}: self.{0}.clone()", f.name)
                        }
                    })
                    .collect();
                methods.push_str(&format!("        return {name} {{ {} }};\n", inits.join(", ")));
            }
            methods.push_str("    }\n");
        }
        "Debug" => {
            methods.push_str("    fun debug(in self) String {\n");
            if s.fields.is_empty() {
                methods.push_str(&format!("        return \"{name} {{{{}}}}\";\n"));
            } else {
                let mut expr = format!("\"{name} {{{{ \"");
                for (i, f) in s.fields.iter().enumerate() {
                    if i > 0 {
                        expr.push_str(" + \", \"");
                    }
                    expr.push_str(&format!(" + \"{0}: \"", f.name));
                    if is_string(&f.ty) {
                        expr.push_str(&format!(" + \"\\\"\" + self.{0} + \"\\\"\"", f.name));
                    } else if is_primitive_copy(&f.ty) {
                        expr.push_str(&format!(" + self.{0}.to_string()", f.name));
                    } else {
                        expr.push_str(&format!(" + self.{0}.debug()", f.name));
                    }
                }
                expr.push_str(" + \" }}\"");
                methods.push_str(&format!("        return {expr};\n"));
            }
            methods.push_str("    }\n");
        }
        "Json" => {
            methods.push_str("    fun to_json(in self) String {\n");
            if s.fields.is_empty() {
                methods.push_str("        return \"{{}}\";\n");
            } else {
                let mut expr = String::from("\"{{\"");
                for (i, f) in s.fields.iter().enumerate() {
                    if i > 0 {
                        expr.push_str(" + \",\"");
                    }
                    expr.push_str(&format!(" + \"\\\"{0}\\\":\"", f.name));
                    if is_string(&f.ty) {
                        expr.push_str(&format!(" + \"\\\"\" + self.{0} + \"\\\"\"", f.name));
                    } else if is_primitive_copy(&f.ty) {
                        expr.push_str(&format!(" + self.{0}.to_string()", f.name));
                    } else {
                        expr.push_str(&format!(" + self.{0}.to_json()", f.name));
                    }
                }
                expr.push_str(" + \"}}\"");
                methods.push_str(&format!("        return {expr};\n"));
            }
            methods.push_str("    }\n");
        }
        other => {
            return Err(format!(
                "line {}, col {}: unknown derive '{other}' on struct '{name}' (expected 'Eq', 'Clone', 'Debug', or 'Json')",
                s.span.line, s.span.col
            ));
        }
    }
    Ok(format!("impl {name} {{\n{methods}}}\n"))
}

fn generate_enum_impl(e: &EnumDef, derive: &str) -> Result<String, String> {
    let name = &e.name;
    let mut methods = String::new();
    match derive {
        "Eq" => {
            methods.push_str(&format!("    fun eq(in self, in other: {name}) Bool {{\n"));
            methods.push_str("        match self {\n");
            for v in &e.variants {
                if v.fields.is_empty() {
                    methods.push_str(&format!(
                        "            case {name}.{0} {{\n                match other {{\n                    case {name}.{0} {{ return true; }}\n                    case _ {{ return false; }}\n                }}\n            }}\n",
                        v.name
                    ));
                } else {
                    let a_binds: Vec<String> = (0..v.fields.len()).map(|i| format!("a{i}")).collect();
                    let b_binds: Vec<String> = (0..v.fields.len()).map(|i| format!("b{i}")).collect();
                    let checks: Vec<String> = v
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(i, ty)| {
                            if is_eq_primitive(ty) {
                                format!("(a{i} == b{i})")
                            } else {
                                format!("a{i}.eq(b{i})")
                            }
                        })
                        .collect();
                    methods.push_str(&format!(
                        "            case {name}.{0}({1}) {{\n                match other {{\n                    case {name}.{0}({2}) {{ return {3}; }}\n                    case _ {{ return false; }}\n                }}\n            }}\n",
                        v.name,
                        a_binds.join(", "),
                        b_binds.join(", "),
                        checks.join(" && ")
                    ));
                }
            }
            methods.push_str("        }\n");
            methods.push_str("    }\n");
        }
        "Clone" => {
            methods.push_str(&format!("    fun clone(in self) {name} {{\n"));
            methods.push_str("        match self {\n");
            for v in &e.variants {
                if v.fields.is_empty() {
                    methods.push_str(&format!(
                        "            case {name}.{0} {{ return {name}.{0}; }}\n",
                        v.name
                    ));
                } else {
                    let binds: Vec<String> = (0..v.fields.len()).map(|i| format!("v{i}")).collect();
                    let clones: Vec<String> = v
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(i, ty)| {
                            if is_primitive_copy(ty) {
                                format!("v{i}")
                            } else {
                                format!("v{i}.clone()")
                            }
                        })
                        .collect();
                    methods.push_str(&format!(
                        "            case {name}.{0}({1}) {{ return {name}.{0}({2}); }}\n",
                        v.name,
                        binds.join(", "),
                        clones.join(", ")
                    ));
                }
            }
            methods.push_str("        }\n");
            methods.push_str("    }\n");
        }
        "Debug" => {
            methods.push_str("    fun debug(in self) String {\n");
            methods.push_str("        match self {\n");
            for v in &e.variants {
                if v.fields.is_empty() {
                    methods.push_str(&format!(
                        "            case {name}.{0} {{ return \"{name}.{0}\"; }}\n",
                        v.name
                    ));
                } else {
                    let binds: Vec<String> = (0..v.fields.len()).map(|i| format!("v{i}")).collect();
                    let mut expr = format!("\"{name}.{0}(\"", v.name);
                    for (i, ty) in v.fields.iter().enumerate() {
                        if i > 0 {
                            expr.push_str(" + \", \"");
                        }
                        if is_string(ty) {
                            expr.push_str(&format!(" + \"\\\"\" + v{i} + \"\\\"\""));
                        } else if is_primitive_copy(ty) {
                            expr.push_str(&format!(" + v{i}.to_string()"));
                        } else {
                            expr.push_str(&format!(" + v{i}.debug()"));
                        }
                    }
                    expr.push_str(" + \")\"");
                    methods.push_str(&format!(
                        "            case {name}.{0}({1}) {{ return {expr}; }}\n",
                        v.name,
                        binds.join(", ")
                    ));
                }
            }
            methods.push_str("        }\n");
            methods.push_str("    }\n");
        }
        "Json" => {
            methods.push_str("    fun to_json(in self) String {\n");
            methods.push_str("        match self {\n");
            for v in &e.variants {
                if v.fields.is_empty() {
                    methods.push_str(&format!(
                        "            case {name}.{0} {{ return \"\\\"{0}\\\"\"; }}\n",
                        v.name
                    ));
                } else {
                    let binds: Vec<String> = (0..v.fields.len()).map(|i| format!("v{i}")).collect();
                    let mut expr = format!("\"{{{{\\\"{0}\\\":[", v.name);
                    expr.push('"');
                    for (i, ty) in v.fields.iter().enumerate() {
                        if i > 0 {
                            expr.push_str(" + \",\"");
                        }
                        if is_string(ty) {
                            expr.push_str(&format!(" + \"\\\"\" + v{i} + \"\\\"\""));
                        } else if is_primitive_copy(ty) {
                            expr.push_str(&format!(" + v{i}.to_string()"));
                        } else {
                            expr.push_str(&format!(" + v{i}.to_json()"));
                        }
                    }
                    expr.push_str(" + \"]}}\"");
                    methods.push_str(&format!(
                        "            case {name}.{0}({1}) {{ return {expr}; }}\n",
                        v.name,
                        binds.join(", ")
                    ));
                }
            }
            methods.push_str("        }\n");
            methods.push_str("    }\n");
        }
        other => {
            return Err(format!(
                "line {}, col {}: unknown derive '{other}' on enum '{name}' (expected 'Eq', 'Clone', 'Debug', or 'Json')",
                e.span.line, e.span.col
            ));
        }
    }
    let _ = format_type_ref;
    Ok(format!("impl {name} {{\n{methods}}}\n"))
}

/// Expands all `@derive(...)` attributes on structs and enums in `program` into concrete `impl` blocks.
pub fn expand_derives(program: &mut Program) -> Result<(), String> {
    let mut generated = Vec::new();
    for s in &program.structs {
        for d in &s.derives {
            generated.push(generate_struct_impl(s, d)?);
        }
    }
    for e in &program.enums {
        for d in &e.derives {
            generated.push(generate_enum_impl(e, d)?);
        }
    }
    for src in generated {
        let tokens = lexer::tokenize(&src)?;
        let parsed = parser::parse(tokens)?;
        program.impls.extend(parsed.impls);
    }
    Ok(())
}
