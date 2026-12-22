# invoicer

Tiny invoice book for a one-person business. Data lives in one JSON file.

    python -m invoicer add INV-1 "Blue mug" 10 4.50   # number, item, quantity, unit price
    python -m invoicer show INV-1
    python -m invoicer list
    python -m invoicer total

`INVOICER_DB` sets the data file (default `invoices.json`).

Bulk pricing: orders of 10 units or more get 5% off the line.

Run the tests: `python -m unittest discover -s tests`
