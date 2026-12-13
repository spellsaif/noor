pub fn emit_int_program(value: i64) -> String {
    format!(
    r#"
    #include<stdio.h>
    #include<stdint.h>

    int main() {{

        int64_t __noor_result = {value}LL;
        printf("%lld\n", (long long) __noor_result);
        return 0;
    }}
    "#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_valid_c_for_positive_integer() {
        let c_code = emit_int_program(42);

        assert!(c_code.contains("int64_t __noor_result = 42LL;"));
        assert!(c_code.contains("return 0;"));
    }
}
