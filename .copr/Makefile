# COPR "make srpm" build method.
# COPR runs: make -f .copr/Makefile srpm outdir=<dir> spec=<spec>
# This runs as root in a Fedora chroot with network access.

outdir ?= $(CURDIR)/rpmbuild
spec   ?= packaging/image-updater.spec
top    := $(abspath $(dir $(lastword $(MAKEFILE_LIST)))/..)

.PHONY: srpm deps

deps:
	dnf -y install cargo git-core rpm-build xz

srpm: deps
	git config --global --add safe.directory '*'
	cd $(top) && ./packaging/make-sources.sh $(outdir)
	cd $(top) && rpmbuild -bs $(spec) \
		--define "_sourcedir $(outdir)" \
		--define "_srcrpmdir $(outdir)"