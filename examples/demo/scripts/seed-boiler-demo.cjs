'use strict';

const { buildBoilerDemo } = require('./boiler-demo.cjs');

async function seedBoilerDemo(endpoint, request = fetch, pause = ms => new Promise(resolve => setTimeout(resolve, ms))) {
    const { series } = buildBoilerDemo();
    async function query(sql) {
        const response = await request(endpoint + '/exec?' + new URLSearchParams({ query: sql }), {
            signal: AbortSignal.timeout(30000),
        });
        if (!response.ok) throw new Error(await response.text());
        return (await response.json()).dataset;
    }

    async function counts() {
        const paths = series.map(s => "'" + s.path + "'").join(',');
        const rows = await query('SELECT path, count(), min(timestamp), max(timestamp) FROM historian_data '
            + 'WHERE path IN (' + paths + ') GROUP BY path');
        return series.map(({ path, points }) => {
            const row = rows.find(r => r[0] === path);
            if (!row) return 0;
            const [, count, first, last] = row;
            if (Date.parse(first) !== points[0][0] || Date.parse(last) !== points[count - 1]?.[0]) {
                throw new Error('Unexpected history for ' + path);
            }
            return count;
        });
    }

    const tables = await query("SELECT table_name FROM tables() WHERE table_name = 'historian_data'");
    const offsets = tables.length ? await counts() : series.map(() => 0);
    for (const [i, { path, points }] of series.entries()) {
        for (let start = offsets[i]; start < points.length; start += 1000) {
            const lines = points.slice(start, start + 1000).map(([time, value]) =>
                'historian_data,path=' + path + ' value_type="float",value=' + value + ',quality=0i ' + time);
            const response = await request(endpoint + '/write?precision=ms', {
                method: 'POST', body: lines.join('\n') + '\n', signal: AbortSignal.timeout(30000),
            });
            if (!response.ok) throw new Error(await response.text());
        }
    }
    for (let attempt = 0; attempt < 30; attempt++) {
        const sizes = await counts();
        if (sizes.every((size, i) => size === series[i].points.length)) {
            return sizes.reduce((sum, size) => sum + size, 0);
        }
        await pause(500);
    }
    throw new Error('Timed out waiting for QuestDB to publish boiler samples');
}

module.exports = { seedBoilerDemo };

if (require.main === module) {
    if (process.argv.includes('--dry-run')) {
        for (const { path, points } of buildBoilerDemo().series) console.log(path, points.length);
    } else {
        const { questdb } = require('../../../config/historian_config.json');
        seedBoilerDemo(questdb.rest_url).then(count => console.log('Verified ' + count + ' samples'))
            .catch(error => { console.error(error); process.exitCode = 1; });
    }
}
