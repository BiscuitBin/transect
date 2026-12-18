#!/bin/sh
# run.sh VARIANT OKFILE BADFILE: check one variant with the repository's pinned mypy, pyright and ty,
# targeting Python 3.11. Prints which lines each checker reports, and writes the full output to
# out-VARIANT.txt. Run after `just sync`. Reaches no network.
#   ./run.sh a use_ok.py use_bad.py      ./run.sh c use_ok.py use_bad.py
#   ./run.sh d use_ok_d.py use_bad_d.py  ./run.sh e use_ok_d.py use_bad_d.py
#   ./run.sh f use_ok_f.py use_bad_f.py
#   ./run.sh g1 use_ok_g1.py use_bad_g1.py   and the same for g2, g4, g5 and g6 (the handle's tenant)
set -eu
cd "$(dirname "$0")"; v=$1; ok=$2; bad=$3
PATH="$(git rev-parse --show-toplevel)/.pixi/envs/default/bin:$PATH"; export PATH PYRIGHT_PYTHON_IGNORE_WARNINGS=1
printf '{"typeCheckingMode":"strict","pythonVersion":"3.11","extraPaths":["%s"],"include":["%s","%s"]}\n' "$v" "$ok" "$bad" > pyrightconfig.json
: > "out-$v.txt"
for f in "$ok" "$bad"; do
  { echo "##### $v / $f / mypy"; MYPYPATH=$v mypy --strict --python-version 3.11 --no-error-summary --show-error-codes --config-file /dev/null --cache-dir /dev/null "$f" 2>&1 | grep -v 'No \[mypy\] section' || true; } > m.txt
  { echo "##### $v / $f / pyright"; pyright "$f" 2>&1 | grep -v '^$' | sed "s#$PWD/##" || true; } > p.txt
  { echo "##### $v / $f / ty"; ty check --python-version 3.11 --extra-search-path "$v" --output-format concise "$f" 2>&1 || true; } > t.txt
  cat m.txt p.txt t.txt >> "out-$v.txt"
  for c in m p t; do
    lines=$(grep -oE "$f:[0-9]+" $c.txt | cut -d: -f2 | sort -un | tr '\n' ' ')
    echo "$v $f $c: lines with a report: ${lines:-none}"
  done
done
rm -f m.txt p.txt t.txt pyrightconfig.json
