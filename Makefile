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
	bash scripts/check-tty.sh target/debug/mut

prefix ?= $(HOME)/.local
install: release
	mkdir -p $(prefix)/bin $(prefix)/share/applications $(prefix)/share/man/man1 $(prefix)/share/icons/hicolor/scalable/apps
	install -m 755 target/release/mut $(prefix)/bin/.mut.new
	mv -f $(prefix)/bin/.mut.new $(prefix)/bin/mut
	cp resources/mut.desktop $(prefix)/share/applications/mut.desktop
	cp resources/mut.1 $(prefix)/share/man/man1/mut.1
	cp resources/mut.svg $(prefix)/share/icons/hicolor/scalable/apps/mut.svg
	@echo "Installed to $(prefix). Ensure $(prefix)/bin is in your PATH."

clean:
	cargo clean
