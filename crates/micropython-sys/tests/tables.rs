//! Tests of the table generator of the build script. The expected values come from the Python
//! scripts of MicroPython.

#[path = "../build/tables.rs"]
mod tables;

use tables::Collected;

const DEFINITIONS: &str = "\
QCFG(BYTES_IN_LEN, (1))
QCFG(BYTES_IN_HASH, (2))
Q()
Q(*)
Q(\\n)
Q( )
Q({:#x})
";

fn scanned(text: &str) -> Collected {
    let mut collected = Collected::default();
    collected.scan(text);
    collected
}

#[test]
fn quotes_protect_the_definitions_from_the_preprocessor() {
    let source = "#include \"py/mpconfig.h\"\nQCFG(A, B)\nQ(utf-8)\nQ( )\n";
    let quoted = tables::quote_qstr_definitions(source);
    assert_eq!(
        quoted,
        "#include \"py/mpconfig.h\"\nQCFG(A, B)\n\"Q(utf-8)\"\n\"Q( )\"\n"
    );
    assert_eq!(tables::unquote_qstr_definitions(&quoted), source);
}

#[test]
fn strings_have_the_identifiers_and_hashes_of_the_scripts() {
    let header = tables::qstr_header(DEFINITIONS, &scanned("int a = MP_QSTR_zebra;"));
    for line in [
        "QDEF0(MP_QSTRnull, 0, 0, \"\")",
        "QDEF0(MP_QSTR_, 5381, 0, \"\")",
        "QDEF0(MP_QSTR___dir__, 36730, 7, \"__dir__\")",
        "QDEF0(MP_QSTR__0x0a_, 46511, 1, \"\\x0a\")",
        "QDEF1(MP_QSTR__brace_open__colon__hash_x_brace_close_, 14850, 5, \"{:#x}\")",
        "QDEF1(MP_QSTR_zebra, ",
    ] {
        assert!(header.contains(line), "no {line} in:\n{header}");
    }
    // A string of the fixed list appears once.
    assert_eq!(header.matches("(MP_QSTR__star_,").count(), 1);
}

#[test]
fn new_strings_are_sorted_and_some_go_in_the_first_pool() {
    let collected = scanned("MP_QSTR_zz MP_QSTR___add__ MP_QSTR_Aa MP_QSTR_zz");
    let header = tables::qstr_header(DEFINITIONS, &collected);
    let position = |line: &str| header.find(line).unwrap_or_else(|| panic!("no {line}"));
    assert!(position("QDEF1(MP_QSTR_Aa,") < position("QDEF0(MP_QSTR___add__,"));
    assert!(position("QDEF0(MP_QSTR___add__,") < position("QDEF1(MP_QSTR_zz,"));
    assert_eq!(header.matches("MP_QSTR_zz,").count(), 1);
}

#[test]
#[should_panic(expected = "string is too long")]
fn a_string_longer_than_the_length_field_stops_the_build() {
    let text = format!("MP_QSTR_{}", "a".repeat(256));
    tables::qstr_header(DEFINITIONS, &scanned(&text));
}

#[test]
fn modules_and_delegations() {
    let collected = scanned(
        "# 1 \"MP_REGISTER_MODULE(MP_QSTR_no, no);\"\n\
         MP_REGISTER_MODULE(MP_QSTR_b, module_b);\n\
         MP_REGISTER_EXTENSIBLE_MODULE(MP_QSTR_a, module_a);\n\
         MP_REGISTER_MODULE_DELEGATION(module_b, attribute_b);\n",
    );
    let header = tables::module_header(&collected);
    assert!(
        header.contains("#define MODULE_DEF_B { MP_ROM_QSTR(MP_QSTR_b), MP_ROM_PTR(&module_b) },")
    );
    assert!(header.contains("#define MICROPY_REGISTERED_MODULES \\\n    MODULE_DEF_B \\\n//"));
    assert!(
        header
            .contains("#define MICROPY_REGISTERED_EXTENSIBLE_MODULES \\\n    MODULE_DEF_A \\\n//")
    );
    assert!(header.contains("EXTENSIBLE_MODULES  1\n"));
    assert!(header.contains("    { MP_ROM_PTR(&module_b), attribute_b }, \\\n"));
    assert!(!header.contains("MP_QSTR_no,"));
}

#[test]
fn a_table_without_extensible_modules_and_delegations() {
    let header = tables::module_header(&scanned("MP_REGISTER_MODULE(MP_QSTR_b, module_b);"));
    assert!(header.contains("EXTENSIBLE_MODULES  0\n"));
    assert!(!header.contains("MICROPY_REGISTERED_EXTENSIBLE_MODULES"));
    assert!(!header.contains("DELEGATIONS"));
}

#[test]
fn root_pointers_are_sorted_and_appear_once() {
    let collected = scanned(
        "MP_REGISTER_ROOT_POINTER(void *b);\n\
         MP_REGISTER_ROOT_POINTER(int a[(2)]);\n\
         MP_REGISTER_ROOT_POINTER(void *b);\n",
    );
    let header = tables::root_pointer_header(&collected);
    assert!(header.ends_with("\n\nint a[(2)];\nvoid *b;\n"), "{header}");
}

#[test]
fn the_version_header_names_the_release() {
    let header = tables::version_header("1.2.3");
    assert!(header.contains("#define MICROPY_GIT_TAG \"v1.2.3\"\n"));
    assert!(header.contains("#define MICROPY_GIT_HASH \"<no hash>\"\n"));
    assert!(header.contains("#define MICROPY_BUILD_DATE \"1970-01-01\"\n"));
}

#[test]
fn only_the_lines_with_registrations_are_kept_for_the_comparison() {
    let mut kept = String::new();
    tables::keep_relevant_lines(
        "# 1 \"a.c\"\nint a;\n# 2 \"a.h\"\nint b;\n# 3 \"a.c\"\nMP_QSTR_c\nMP_REGISTER_ROOT_POINTER(x);\n",
        &mut kept,
    );
    assert_eq!(
        kept,
        "# 3 \"a.c\"\nMP_QSTR_c\nMP_REGISTER_ROOT_POINTER(x);\n"
    );
}

#[test]
#[should_panic(expected = "a registration that the generator cannot read")]
fn a_registration_that_cannot_be_read_stops_the_build() {
    scanned("MP_REGISTER_MODULE(MP_QSTR_b,");
}

#[test]
#[should_panic(expected = "a registration that the generator cannot read")]
fn one_bad_registration_on_a_line_stops_the_build() {
    scanned("MP_REGISTER_ROOT_POINTER(int a); MP_REGISTER_MODULE(b, module_b);");
}
