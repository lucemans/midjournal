root := justfile_directory()

tutor:
    cargo build --manifest-path "{{root}}/cli/Cargo.toml"
    EDITOR="nvim -u {{root}}/nvim/tutor.lua" "{{root}}/cli/target/debug/midjournal" tutor
