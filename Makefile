# ao-csmg — developer entry points. See ../ao/LAYOUT-conventions.md.
.PHONY: help build tests unit-tests integration-tests doc-tests \
mutation-tests cli-tests catalog man check-man docs deploy undeploy verify \
fmt clippy

help:              ## list the targets
	@grep -hE '^[a-z][a-z0-9-]*:.*##' $(MAKEFILE_LIST) \
	  | sed -e 's/:[^#]*##/	/' | sort | expand -t 20

build:        ## cargo build the workspace
	cargo build --workspace

tests:             ## the five TEST suites; catalog + mutants are opt-in
	bash scripts/aoex.sh csmg test --skip mutation --skip catalog

unit-tests:        ## the #[cfg(test)] modules inside the crates
	bash scripts/aoex.sh csmg test unit

integration-tests: ## tests/*.rs — each its own crate, public API only
	bash scripts/aoex.sh csmg test integration

doc-tests:         ## the examples in the doc comments
	bash scripts/aoex.sh csmg test doc

mutation-tests:    ## does a test actually ASSERT? (cargo-mutants; slow)
	bash scripts/aoex.sh csmg test mutation

cli-tests:         ## the shell scenario suite (specs/test/cli/scenarios.tab)
	bash scripts/aoex.sh csmg test cli

catalog:           ## what is testable here, and what tests it
	bash scripts/aoex.sh csmg test catalog


man:          ## regenerate committed man pages from the clap tree
	bash scripts/aoex.sh csmg generate man

docs:         ## build the API docs into target/doc
	bash scripts/aoex.sh csmg generate docs

check-man:    ## fail if committed man pages drift from the CLI
	bash scripts/aoex.sh csmg generate man >/dev/null && git diff --quiet -- cli/man \
	  || { echo "man pages stale — commit the regenerated cli/man"; exit 1; }

deploy:            ## deploy by the host method, into $$AO_HOME (default /usr/local)
	bash scripts/aoex.sh csmg install host

undeploy:          ## remove the host deployment
	bash scripts/aoex.sh csmg uninstall host

verify:            ## check the host install: present, current, unmodified
	bash scripts/aoex.sh csmg verify host







fmt:
	cargo fmt --all

clippy:
	cargo clippy --workspace --all-targets
