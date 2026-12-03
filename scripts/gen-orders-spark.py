#!/usr/bin/env python3
"""Write tests/fixtures/orders-spark from examples/orders.csv.

Spark 4.3.x (this script was last run with PySpark 4.3.0) reads the
sales CSV, partitions by region, and writes one Parquet file per row so
the folder has several part files plus Spark housekeeping (_SUCCESS and
.crc files). The PARQUET reader tests that folder; CI does not run Spark.

From the repo root:

    python3 scripts/gen-orders-spark.py
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

from pyspark.sql import SparkSession

ROOT = Path(__file__).resolve().parents[1]
CSV = ROOT / "examples" / "orders.csv"
OUT = ROOT / "tests" / "fixtures" / "orders-spark"


def main() -> int:
    if not CSV.is_file():
        print(f"missing {CSV}", file=sys.stderr)
        return 1
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.parent.mkdir(parents=True, exist_ok=True)

    spark = (
        SparkSession.builder.master("local[2]")
        .appName("portable-pipelines-orders-spark")
        .config("spark.ui.enabled", "false")
        .config("spark.sql.shuffle.partitions", "3")
        .getOrCreate()
    )
    try:
        df = (
            spark.read.option("header", "true")
            .option("inferSchema", "true")
            .csv(str(CSV))
        )
        (
            df.repartition(3)
            .write.mode("overwrite")
            .option("maxRecordsPerFile", 1)
            .partitionBy("region")
            .parquet(str(OUT))
        )
    finally:
        spark.stop()

    parts = sorted(p for p in OUT.rglob("*.parquet") if p.is_file())
    print(f"wrote {OUT.relative_to(ROOT)} ({len(parts)} parquet files)")
    for p in parts:
        print(f"  {p.relative_to(OUT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
