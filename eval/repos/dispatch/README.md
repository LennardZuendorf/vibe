# dispatch

Books parcels with a courier and prints what each customer is billed.

```bash
PYTHONPATH=src python3 -m dispatch manifest parcels.csv
PYTHONPATH=src python3 -m unittest discover -s tests
```

A manifest has one parcel per line: `ref,customer,postcode,grams`.

## Rules

- The primary courier of a zone is the cheapest one that serves it. Between equally cheap
  couriers it is the fastest.
- The price is the courier's base price plus its rate for each started kilogram.
- A customer's discount applies to their own parcels only.
