fn main() {
    lipos_build::compile("*.lipos");
    cell_build::emit_linker_script();
}
