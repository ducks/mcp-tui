.PHONY: dev test lint fmt check build release demo record-demo

dev:
	cargo run --locked -- $(ARGS)
test:
	cargo test --locked
lint:
	cargo clippy --locked --all-targets -- -D warnings
fmt:
	cargo fmt
check:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
build:
	cargo build --locked --release
release:
	python3 scripts/release.py

# Explicit permissions for the repository's synthetic fixture only.
demo:
	cargo run --locked -- --allow-stdio --read-only --allow-read shelves --allow-read books --allow-read book profiles run profiles/mock-library.toml

DEMO_OUTPUT ?= demo.cast
record-demo:
	cargo build --locked
	python3 scripts/record-demo.py $(DEMO_OUTPUT)
