.PHONY: all deploy-local install-user refresh-gui uninstall-user test-deploy

all: target/release/cartridges

# Reuse the release build for an offline install from this checkout.
target/release/cartridges: Cargo.toml Cargo.lock $(shell find src assets crates -type f)
	cargo build --locked --release --bin cartridges --target-dir target

deploy-local: all
	python3 scripts/deploy.py --local

install-user: all
	python3 scripts/deploy.py

refresh-gui: all
	python3 scripts/deploy.py --start

uninstall-user:
	python3 scripts/deploy.py --remove

test-deploy: all
	python3 scripts/test-deploy.py
