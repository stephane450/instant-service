const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');

// Read-only integration tests: synthetic rows, no table creation or data writes.
const endpoint = process.env.QUESTDB_TEST_URL;
const sql = fs.readFileSync('src/historian/client.rs', 'utf8')
    .match(/const CONSUMPTION_TOTALS_SQL: &str = r#"([\s\S]*?)"#;/)[1];

async function totals(source) {
    const query = sql.replace('FROM historian_data', `FROM (${source})`)
        .replace('$1', "'test'")
        .replace('$2', 'cast(0 AS TIMESTAMP)')
        .replace('$3', 'cast(1000000000000000 AS TIMESTAMP)');
    const response = await fetch(`${endpoint}/exec?${new URLSearchParams({ query })}`);
    const body = await response.json();
    assert.ok(response.ok && !body.error, JSON.stringify(body));
    assert.equal(body.dataset.length, 1);
    return body.dataset[0].map(value => value ?? 0);
}

function source(samples) {
    return samples.map(([timestamp, value, kind = 'float']) =>
        `SELECT cast(${timestamp} AS TIMESTAMP) timestamp, 'test' path, '${kind}' value_type, cast(${value ?? 'null'} AS DOUBLE) value`
    ).join(' UNION ALL ');
}

test('database totals preserve resets, power integration and numeric conversions', { skip: !endpoint }, async () => {
    const cases = [
        [[ [0, 95], [3600000000, 100], [7200000000, 5] ], [10, 150]],
        [[ [0, 2], [3600000000, 4], [10800000000, 6] ], [4, 13]],
        [[ [0, 9] ], [0, 0]],
        [[ [0, 1.9, 'int'], [3600000000, 3.9, 'int'] ], [2, 2]],
        [[ [0, null, 'bool'], [3600000000, 5, 'bool'] ], [1, 0.5]],
        [[ [0, 1], [1000000000, 100, 'string'], [3600000000, 3] ], [2, 2]],
    ];
    for (const [samples, expected] of cases) assert.deepEqual(await totals(source(samples)), expected);
    assert.deepEqual(await totals(`${source([[0, 1]])} FROM long_sequence(1) WHERE false`), [0, 0]);
});

test('database totals cover more than 100000 readings and return one row', { skip: !endpoint }, async () => {
    const result = await totals("SELECT cast(x AS TIMESTAMP) timestamp, 'test' path, 'float' value_type, cast(x AS DOUBLE) value FROM long_sequence(100005)");
    assert.equal(result[0], 100004);
});
