#!/usr/bin/env bash
# The pre-publish release-notes gate, shared by release.yml and rehearse-release-notes.yml.
# Usage: tools/run-release-notes-gate.sh <tag>  (reads GH_TOKEN and GITHUB_REPOSITORY)
set -eo pipefail

tag="$1"

# RESOLVE THE INTERPRETER, DO NOT NAME ONE. Hard-coding `python` made this
# wrapper CI-only: the name exists there because actions/setup-python shims it,
# and not on a machine carrying only `python3`, where the gate died with exit
# 127 and a message that reads like a broken checker (carve-rs#2344). Pinning
# `python3` instead would privilege the other environment just as arbitrarily,
# so both names are probed and `PYTHON` overrides. Resolving before the release
# lookup keeps the environment failure separate from the gate's own verdict.
python_bin="${PYTHON:-}"
if [ -z "$python_bin" ]; then
  for candidate in python3 python; do
    if command -v "$candidate" >/dev/null 2>&1; then
      python_bin="$candidate"
      break
    fi
  done
fi
if [ -z "$python_bin" ]; then
  echo "::error::No Python interpreter found. Looked for python3 and python on PATH; set PYTHON to name one."
  exit 1
fi

release="$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=100" --paginate \
  | jq -cs --arg tag "$tag" '[.[][] | select(.tag_name == $tag)] | first // empty')"
# The REST list can leave out a fresh draft for a long time; GraphQL lists it (carve-rs 0.1.15).
if [ -z "$release" ]; then
  owner="${GITHUB_REPOSITORY%%/*}"
  name="${GITHUB_REPOSITORY#*/}"
  id="$(gh api graphql -f owner="$owner" -f name="$name" -f query='
    query($owner: String!, $name: String!) {
      repository(owner: $owner, name: $name) {
        releases(first: 20, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { tagName databaseId } }
      }
    }' | jq -r --arg tag "$tag" '[.data.repository.releases.nodes[] | select(.tagName == $tag) | .databaseId] | first // empty')"
  if [ -n "$id" ]; then
    release="$(gh api "repos/$GITHUB_REPOSITORY/releases/$id")"
  fi
fi
if [ -z "$release" ]; then
  echo "::error::No release for $tag. Write its notes first."
  exit 1
fi
printf '%s' "$release" | "$python_bin" tools/check-release-notes.py \
  --tag "$tag" --repo "$GITHUB_REPOSITORY"
