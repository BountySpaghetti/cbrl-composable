WASM_DIR := target/wasm32v1-none/release
CONTRACTS := -p oracle -p stable_token -p cdp_vault -p liquidation_pool

.PHONY: build wasm-v2 test clean-deploy demo

# The "v2" oracle is the same contract with a bumped version constant: real,
# different WASM for the dependency-upgrade tests and the live upgrade demo.
wasm-v2:
	cargo build --target wasm32v1-none --release -p oracle --features v2
	cp $(WASM_DIR)/oracle.wasm target/oracle_v2.wasm

build: wasm-v2
	cargo build --target wasm32v1-none --release $(CONTRACTS)

test: build
	cargo test --workspace

clean-deploy:
	./scripts/clean-deploy.sh

demo:
	./scripts/demo.sh
