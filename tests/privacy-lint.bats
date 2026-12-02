# Exercise the real lint command against a disposable index.
setup() {
  lint="$BATS_TEST_DIRNAME/lint-privacy.py"
  command -v gitleaks >/dev/null || skip 'run with Gitleaks installed'
  cd "$BATS_TEST_TMPDIR"
  git init -q
}

@test "the staged snapshot rejects sensitive paths, tokens and private addresses without echoing them" {
  mkdir docs
  address="contributor@sample-company."
  address="${address}org"
  token="ghp_$(printf '%s' 'aB3cD4eF5gH6' 'iJ7kL8mN9oP0' 'qR1sT2uV3wX4')"
  printf '%s\n' "$address" "$token" >docs/example.md
  touch .env.production backup.p12
  git add -f .
  : >docs/example.md
  run python3 "$lint"
  [ "$status" -eq 1 ]
  [[ "$output" == *".env.production"* && "$output" == *"backup.p12"* ]] || false
  [[ "$output" == *"personal email"* && "$output" == *"github-pat"* ]] || false
  [[ "$output" != *"$address"* && "$output" != *"$token"* ]] || false
}

@test "sample addresses and empty environment templates pass" {
  printf '%s\n' 'USER=contributor@example.invalid' >.env.example
  git add -f .env.example
  run python3 "$lint"
  [ "$status" -eq 0 ]
}
