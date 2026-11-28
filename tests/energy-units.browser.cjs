// Actual meter editor in headless Chrome, with an isolated HTTP fixture.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const repository = path.resolve(__dirname, '..');
const chrome = [process.env.ENERGY_TEST_CHROME,
    path.join(process.env.LOCALAPPDATA || '', 'ms-playwright/chromium-1248/chrome-win64/chrome.exe'),
    'C:/Program Files/Google/Chrome/Application/chrome.exe', '/usr/bin/chromium', '/usr/bin/google-chrome',
].find(file => file && fs.existsSync(file));
if (!chrome) throw Error('Set ENERGY_TEST_CHROME to a Chrome/Chromium executable.');
const catalogue = [
    { input_unit: 'W', output_unit: 'kWh', factor: 0.001, default_output: true },
    { input_unit: 'L/min', output_unit: 'L', factor: 60, default_output: true },
    { input_unit: 'L/min', output_unit: 'm³', factor: 0.06, default_output: false },
];
let meters = [];
const writes = [];
const scripts = new Set(['meter-filters', 'alert-rules', 'meter-csv', 'meter-csv-preview', 'meter-csv-ui',
    'meter-tree-model', 'meter-tree-guides', 'meter-tree-operations', 'meter-tree-editors', 'meter-tree', 'meter-views', 'meter-units', 'app']);
const html = fs.readFileSync(path.join(repository, 'web/energy/index.html'), 'utf8')
    .replace(/<script src="([^"]+)"[^>]*><\/script>/g, (tag, url) => {
        const name = path.posix.basename(url.split('?')[0], '.js');
        return url.startsWith('/energy/') && scripts.has(name) ? tag : '';
    })
    .replace('</head>', `<script>window.lucide={createIcons(){}};window.InstantServiceErrorBanner={async handleApiError(r){throw Error(await r.text())}};</script></head>`)
    .replace('</body>', '<script src="/test.js"></script></body>');
const checks = async function () {
    const get = id => document.getElementById(id);
    const check = (condition, message) => { if (!condition) throw Error(message); };
    const fill = (id, value) => { get(id).value = value; get(id).dispatchEvent(new Event('input', { bubbles: true })); };
    const wait = async predicate => {
        for (let i = 0; i < 100; i++) { if (predicate()) return; await new Promise(r => setTimeout(r, 25)); }
        throw Error('Editor initialization timed out');
    };
    try {
        await wait(() => get('meterInputUnitSuggestions').children.length && get('meterUsageOptions').children.length);
        document.querySelector('[data-tab="meters"]').click();
        get('newMeterBtn').click();
        fill('meterNameInput', 'Water');
        get('meterKindSelect').value = 'Power';
        get('meterKindSelect').dispatchEvent(new Event('change'));
        fill('meterContextPathInput', 'water.flow');
        get('meterUsageOptions').querySelector('input').checked = true;
        fill('meterInputUnitInput', 'L/min');
        check(get('meterUnitInput').value === 'L', 'Default output unit');
        fill('meterUnitInput', 'm³');
        check(get('meterConversionPreview').textContent.includes('0.06'), 'Automatic preview');
        check(!get('meterIntegrationFactorInput').disabled, 'Suggested factor must remain editable');
        check(get('meterIntegrationFactorInput').placeholder === '0.06', 'Suggested factor placeholder');
        fill('meterIntegrationFactorInput', '0.12');
        check(get('meterConversionPreview').textContent.includes('0.12'), 'Manual override preview');
        fill('meterIntegrationFactorInput', '');
        check(get('meterConversionPreview').textContent.includes('0.06'), 'Clearing restores the suggestion');
        check(get('meterForm').checkValidity(), 'Automatic form must be valid');
        fill('meterUnitInput', 'kWh');
        check(!get('meterForm').checkValidity(), 'Cross-family conversion requires an explicit factor');
        fill('meterIntegrationFactorInput', '0.12');
        check(get('meterForm').checkValidity(), 'Cross-family conversion must be allowed with an explicit factor');
        check(get('meterConversionPreview').textContent.includes('Attention'), 'Cross-family warning must remain visible');
        get('meterForm').requestSubmit();
        await wait(() => !get('meterDialog').classList.contains('show'));
        get('newMeterBtn').click();
        fill('meterNameInput', 'Custom');
        get('meterKindSelect').value = 'Power';
        get('meterKindSelect').dispatchEvent(new Event('change'));
        fill('meterContextPathInput', 'custom.flow');
        get('meterUsageOptions').querySelector('input').checked = true;
        fill('meterInputUnitInput', 'items/min');
        fill('meterUnitInput', 'items');
        check(!get('meterForm').checkValidity(), 'Custom factor must be required');
        fill('meterIntegrationFactorInput', '-1');
        check(!get('meterForm').checkValidity(), 'Negative factor must be refused');
        fill('meterIntegrationFactorInput', '60');
        check(get('meterForm').checkValidity(), 'Valid custom factor');
        get('meterForm').requestSubmit();
        await wait(() => !get('meterDialog').classList.contains('show'));
        document.body.innerHTML = '<pre id="test-result">PASS</pre>';
    } catch (error) {
        document.body.innerHTML = '<pre id="test-result"></pre>';
        get('test-result').textContent = error.stack;
    }
};
const server = http.createServer(async (request, response) => {
    const url = new URL(request.url, 'http://localhost');
    const json = value => { response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify(value)); };
    if (url.pathname === '/') { response.setHeader('Content-Type', 'text/html; charset=utf-8'); return response.end(html); }
    if (url.pathname === '/test.js') { response.setHeader('Content-Type', 'application/javascript'); return response.end(`(${checks})();`); }
    if (url.pathname === '/api/energy/integration-units') return json(catalogue);
    if (url.pathname === '/api/energy/usages') return json([{ id: 'u', name: 'Water' }]);
    if (url.pathname === '/api/energy/meters') {
        if (request.method === 'POST') {
            const chunks = []; for await (const chunk of request) chunks.push(chunk);
            const meter = JSON.parse(Buffer.concat(chunks)); writes.push(meter);
            meters.push({ ...meter, id: String(meters.length) }); return json(meters.at(-1));
        }
        return json(meters);
    }
    if (url.pathname.startsWith('/api/')) return json([]);
    const file = path.resolve(repository, 'web', '.' + url.pathname);
    if (!file.startsWith(path.join(repository, 'web') + path.sep) || !fs.existsSync(file)) { response.statusCode = 404; return response.end(); }
    response.setHeader('Content-Type', file.endsWith('.js') ? 'application/javascript' : 'text/css');
    response.end(fs.readFileSync(file));
});
(async () => {
    let browser;
    try {
        server.listen(0, '127.0.0.1'); await once(server, 'listening');
        fs.mkdirSync(path.join(repository, 'target'), { recursive: true });
        const profile = fs.mkdtempSync(path.join(repository, 'target', 'energy-units-browser-'));
        browser = spawn(chrome, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
            `--user-data-dir=${profile}`, '--dump-dom', '--virtual-time-budget=15000', `http://127.0.0.1:${server.address().port}`], { windowsHide: true });
        let output = ''; browser.stdout.on('data', data => { output += data; });
        let errors = ''; browser.stderr.on('data', data => { errors += data; });
        const timer = setTimeout(() => browser.kill(), 30000);
        try { await once(browser, 'close'); } finally { clearTimeout(timer); }
        assert.match(output, /id="test-result">PASS<\/pre>/, output.slice(-3000) || errors);
        assert.equal(writes.length, 2);
        assert.deepEqual(writes[0].kind.Power, { context_path: 'water.flow', input_unit: 'L/min', integration_factor: 0.12 });
        assert.equal(writes[0].unit, 'kWh');
        assert.equal(writes[1].kind.Power.integration_factor, 60);
        console.log('PASS: meter editor automatic/custom conversion, validation, and saved units.');
    } finally { browser?.kill(); server.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
