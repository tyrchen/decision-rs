build:
	@cargo build --workspace --all-features

test:
	@cargo nextest run --all-features
	@cargo test --workspace --all-features

test-no-retry:
	@cargo test -p decision-rs --no-default-features --features derive --lib
	@cargo test -p decision-rs --no-default-features --features derive --test wire

test-concurrency:
	@cargo nextest run -p decision-rs --all-features --test wire -E 'test(test_should_include_semaphore_wait_in_deadline_across_clones)' --stress-count 100

test-live-jev:
	@cargo test -p decision-rs --all-features --test live test_should_accept_jev_114_protocol -- --ignored

test-live-cloudflare:
	@cargo test -p decision-rs --all-features --test live test_should_accept_cloudflare_clef_protocol -- --ignored

test-live-gemini:
	@cargo test -p decision-rs --all-features --test live test_should_accept_hosted_protocol::case_4 -- --ignored --exact

test-live-gemini-token:
	@cargo test -p decision-rs --all-features --test live test_should_accept_gemini_access_token -- --ignored --exact --nocapture

test-live-images:
	@cargo test -p decision-rs --all-features --test live test_should_accept_image_evidence -- --ignored

test-live:
	@cargo nextest run --all-features -- --ignored

docs:
	@cargo doc -p decision-rs --all-features --no-deps --open

lint:
	@cargo +nightly fmt --all -- --check
	@cargo clippy --workspace --all-targets --all-features --tests --benches -- -D warnings
	@$(MAKE) lint-boundaries

lint-boundaries:
	@cargo clippy --workspace --lib --all-features -- -D warnings -W clippy::pedantic -W clippy::unwrap_used -W clippy::expect_used -W clippy::indexing_slicing -W clippy::panic

feature-check:
	@cargo hack --feature-powerset --no-dev-deps check -p decision-rs

audit:
	@cargo audit
	@cargo deny check

secret-check:
	@gitleaks git --pre-commit --staged --redact --no-banner .

publish-check:
	@cargo publish --workspace --all-features --dry-run

publish:
	@cargo publish --workspace --all-features

release:
	@cargo release tag --execute
	@git cliff -o CHANGELOG.md
	@git commit -a -n -m "Update CHANGELOG.md" || true
	@git push origin master
	@cargo release push --execute

update-submodule:
	@git submodule update --init --recursive --remote

.PHONY: build test test-no-retry test-concurrency test-live test-live-jev test-live-cloudflare test-live-gemini test-live-gemini-token test-live-images docs lint lint-boundaries feature-check audit secret-check publish-check publish release update-submodule
