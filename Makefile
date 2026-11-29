.PHONY: build release fast run test fmt fmt-check clippy check check-tty install clean

build:
	cargo build

release:
	cargo build --release

fast:
	cargo build --profile fastdev

run:
	cargo run --

test:
	cargo test

fmt:
	cargo fmt

fmt-check:
	cargo fmt --check

clippy:
	cargo clippy --all-targets -- -D warnings

check: fmt-check clippy test

check-tty: build
	bash scripts/check-tty.sh target/debug/muT

prefix ?= $(HOME)/.local
install: release
	mkdir -p $(prefix)/bin $(prefix)/share/applications $(prefix)/share/man/man1 $(prefix)/share/icons/hicolor/scalable/apps
	cp target/release/muT $(prefix)/bin/muT
	cp resources/muT.desktop $(prefix)/share/applications/muT.desktop
	cp resources/muT.1 $(prefix)/share/man/man1/muT.1
	cp resources/muT.svg $(prefix)/share/icons/hicolor/scalable/apps/muT.svg
	@echo "Installed to $(prefix). Ensure $(prefix)/bin is in your PATH."

clean:
	cargo clean
