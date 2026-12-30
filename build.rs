fn main() {
    embed_resource::compile("napkin.rc", embed_resource::NONE).manifest_optional().unwrap();
}
