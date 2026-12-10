fn main() {
    lipos_build::compile("*.lps");
    cell_build::emit_linker_script();
}
