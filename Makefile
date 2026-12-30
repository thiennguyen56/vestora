.PHONY: format format-check lint test web-build check

format:
	cargo fmt --all

format-check:
	cargo fmt --all -- --check

lint:
	cargo clippy --workspace --all-targets -- -D warnings
	npm --prefix apps/web run typecheck

test:
	cargo test --workspace

web-build:
	npm --prefix apps/web run build

check: format-check lint test web-build
