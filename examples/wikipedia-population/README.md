# U.S. states by population

Wikipedia publishes a table of U.S. states and territories by population.
`HTTP` fetches that page. `UNTAG` removes the markup and `HTMLDECODE` turns
the character references into characters. The stages around those two keep
the first table and line the columns up.

Run these from the folder that contains `pipe` (the repository root, if you
built from source). Each Windows command is one double-quoted line. The
numbers below are from 30 November 2026. Wikipedia updates the table, so a
later run can print different counts.

`table.html` in this folder is a compact copy of the first table, with the
same cells. Nested links and a couple of character references stand in for
the live markup. To reshape that file instead of fetching the page, write
`< examples/wikipedia-population/table.html` in place of
`http get … lines`.

## Top 10 states by population

Windows, from the folder that contains `pipe.exe`:

```text
pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | frtarget locate ,<table, | totarget locate ,</table>, | change ,<tr,~<tr, | change ,<td,@<td, | change ,<th,@<th, | untag | htmldecode blank | join * | split ~ | zone 2.1 verify /0123456789/ | take 10 | spec fieldseparator @ field 2 1.4 right field 3 strip 7 field 4 23.12 right field 5 37.12 right field 6 50.5 right | preface strliteral /Rank  State              2025 est.   2020 census Seats/ | console"
```

Linux and macOS:

```text
./pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | frtarget locate ,<table, | totarget locate ,</table>, | change ,<tr,~<tr, | change ,<td,@<td, | change ,<th,@<th, | untag | htmldecode blank | join * | split ~ | zone 2.1 verify /0123456789/ | take 10 | spec fieldseparator @ field 2 1.4 right field 3 strip 7 field 4 23.12 right field 5 37.12 right field 6 50.5 right | preface strliteral /Rank  State              2025 est.   2020 census Seats/ | console"
```

Output:

```text
Rank  State              2025 est.   2020 census Seats
   1  California        39,355,309    39,538,223    52
   2  Texas             31,709,821    29,145,505    38
   3  Florida           23,462,518    21,538,187    28
   4  New York          20,002,427    20,201,249    26
   5  Pennsylvania      13,059,432    13,002,700    17
   6  Illinois          12,719,141    12,812,508    17
   7  Ohio              11,900,510    11,799,448    15
   8  Georgia           11,302,748    10,711,908    14
   9  North Carolina    11,197,968    10,439,388    14
  10  Michigan          10,127,884    10,077,331    13
```

## What the pipeline does

`http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines`
fetches the page and writes one HTML line per record.

`frtarget locate ,<table,` starts copying at the first record that contains
`<table`. `totarget locate ,</table>,` copies through the first record that
contains `</table>`. Together they keep the first table and drop the rest of
the page.

The three `change` stages mark the structure of that table.
`change ,<tr,~<tr,` puts a `~` in front of each row.
`change ,<td,@<td,` and `change ,<th,@<th,` put an `@` in front of each cell.

`untag` removes every tag. Nested tags such as an `<a>` around a state name
leave only the name. The `~` and `@` marks sit in front of the tags, so they
stay in the text.

`htmldecode blank` turns character references into characters. `BLANK`
writes a space for a non-breaking space, so `&nbsp;` becomes an ordinary
blank.

`join *` concatenates those cell texts into one record. `split ~` breaks that
record at the row marks, so each table row is one record again.

`zone 2.1 verify /0123456789/` looks at column 2, length 1. After the tags
are gone, a state row starts with `@` and then a digit, the rank. VERIFY
keeps the rows whose rank is a number, which is the 50 states.

`take 10` keeps the first ten of those rows, the ten largest states.

`spec fieldseparator @` reads `@` as the field break. Field 2 is the rank,
right-aligned in columns 1 through 4. Field 3 is the state name, stripped of
extra blanks and placed at column 7. Fields 4, 5, and 6 are the 2025
estimate, the 2020 census, and the House seats, each right-aligned.

`preface strliteral /Rank  State              2025 est.   2020 census Seats/`
writes the heading first, then copies the ten rows.

## States that lost people since 2020

Windows, from the folder that contains `pipe.exe`:

```text
pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | frtarget locate ,<table, | totarget locate ,</table>, | change ,<tr,~<tr, | change ,<td,@<td, | change ,<th,@<th, | untag | htmldecode blank | join * | split ~ | zone 2.1 verify /0123456789/ | change /,// | spec fieldseparator @ field 3 strip 1 field 4 21.12 right field 5 35.12 right | pick word -2 < word -1 | preface strliteral /State                  2025 est.   2020 census/ | console"
```

Linux and macOS:

```text
./pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | frtarget locate ,<table, | totarget locate ,</table>, | change ,<tr,~<tr, | change ,<td,@<td, | change ,<th,@<th, | untag | htmldecode blank | join * | split ~ | zone 2.1 verify /0123456789/ | change /,// | spec fieldseparator @ field 3 strip 1 field 4 21.12 right field 5 35.12 right | pick word -2 < word -1 | preface strliteral /State                  2025 est.   2020 census/ | console"
```

Output:

```text
State                  2025 est.   2020 census
California              39355309      39538223
New York                20002427      20201249
Illinois                12719141      12812508
Louisiana                4618789       4657757
Mississippi              2954160       2961279
West Virginia            1766147       1793716
Hawaii                   1432820       1455271
```

The fetch, the first table, the row and cell marks, `UNTAG`, `HTMLDECODE`,
and the rank filter are the same as before.

`change /,//` removes commas from the numbers.

`spec fieldseparator @ field 3 strip 1 field 4 21.12 right field 5 35.12 right`
keeps the state name and the two population counts.

`pick word -2 < word -1` keeps a row when the second-to-last word is less
than the last word. Those words are the 2025 estimate and the 2020 census,
so the pipeline keeps the states that lost people.

`preface strliteral /State                  2025 est.   2020 census/` writes
the heading first.

## All 50 states, sorted to states.csv

Windows, from the folder that contains `pipe.exe`:

```text
pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | frtarget locate ,<table, | totarget locate ,</table>, | change ,<tr,~<tr, | change ,<td,@<td, | change ,<th,@<th, | untag | htmldecode blank | join * | split ~ | zone 2.1 verify /0123456789/ | change /,// | spec fieldseparator @ field 3 strip 1 /,/ next field 4 next /,/ next field 5 next /,/ next field 6 next | sort | preface strliteral /state,est_2025,census_2020,house_seats/ | > states.csv"
```

Linux and macOS:

```text
./pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | frtarget locate ,<table, | totarget locate ,</table>, | change ,<tr,~<tr, | change ,<td,@<td, | change ,<th,@<th, | untag | htmldecode blank | join * | split ~ | zone 2.1 verify /0123456789/ | change /,// | spec fieldseparator @ field 3 strip 1 /,/ next field 4 next /,/ next field 5 next /,/ next field 6 next | sort | preface strliteral /state,est_2025,census_2020,house_seats/ | > states.csv"
```

The fetch through the rank filter is the same as before.
`change /,//` removes commas from the numbers.

`spec fieldseparator @ field 3 strip 1 /,/ next field 4 next /,/ next field 5 next /,/ next field 6 next`
writes the state name, the 2025 estimate, the 2020 census, and the House
seats, with a comma between each field.

`sort` orders those records by the whole line, which is alphabetical by
state. `preface strliteral /state,est_2025,census_2020,house_seats/` writes
the heading after that sort, so the heading stays on top.

`>` writes `states.csv` in the current directory:

```text
state,est_2025,census_2020,house_seats
Alabama,5193088,5024279,7
Alaska,737270,733391,1
Arizona,7623818,7151502,9
Arkansas,3114791,3011524,4
California,39355309,39538223,52
Colorado,6012561,5773714,8
Connecticut,3688496,3605944,5
Delaware,1059952,989948,1
Florida,23462518,21538187,28
Georgia,11302748,10711908,14
Hawaii,1432820,1455271,2
Idaho,2029733,1839106,2
Illinois,12719141,12812508,17
Indiana,6973333,6785528,9
Iowa,3238387,3190369,4
Kansas,2977220,2937880,4
Kentucky,4606864,4505836,6
Louisiana,4618789,4657757,6
Maine,1414874,1362359,2
Maryland,6265347,6177224,8
Massachusetts,7154084,7029917,9
Michigan,10127884,10077331,13
Minnesota,5830405,5706494,8
Mississippi,2954160,2961279,4
Missouri,6270541,6154913,8
Montana,1144694,1084225,2
Nebraska,2018006,1961504,3
Nevada,3282188,3104614,4
New Hampshire,1415342,1377529,2
New Jersey,9548215,9288994,12
New Mexico,2125498,2117522,3
New York,20002427,20201249,26
North Carolina,11197968,10439388,14
North Dakota,799358,779094,1
Ohio,11900510,11799448,15
Oklahoma,4123288,3959353,5
Oregon,4273586,4237256,6
Pennsylvania,13059432,13002700,17
Rhode Island,1114521,1097379,2
South Carolina,5570274,5118425,7
South Dakota,935094,886667,1
Tennessee,7315076,6910840,9
Texas,31709821,29145505,38
Utah,3538904,3271616,4
Vermont,644663,643077,1
Virginia,8880107,8631393,11
Washington,8001020,7705281,10
West Virginia,1766147,1793716,2
Wisconsin,5972787,5893718,8
Wyoming,588753,576851,1
```
