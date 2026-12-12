const catalogue = document.getElementById("catalogue-products");
const selector = "[data-description-preview]";
const widths = new Map();
const pending = new Set();
let frame = 0;
const segmenter = typeof Intl.Segmenter === "function"
    ? new Intl.Segmenter(undefined, { granularity: "word" })
    : null;

function wordEnds(source) {
    if (!segmenter) return Array.from(source.matchAll(/\S+/gu), match => match.index + match[0].length);

    const ends = [];
    for (const { index, segment, isWordLike } of segmenter.segment(source)) {
        const end = index + segment.length;
        if (isWordLike && !/^[-‐‑][\p{L}\p{N}]/u.test(source.slice(end, end + 3))) ends.push(end);
    }
    return ends;
}

function updatePreview(element) {
    const node = element.firstChild;
    if (node?.nodeType !== Node.TEXT_NODE) return;

    const source = element.dataset.descriptionPreview;
    if (node.data !== source) node.data = source;
    if (element.scrollHeight <= element.clientHeight) return;

    const ends = [0, ...wordEnds(source)];
    let lower = 0;
    let upper = ends.length;
    while (upper - lower > 1) {
        const middle = Math.floor((lower + upper) / 2);
        node.data = source.slice(0, ends[middle]) + "...";
        if (element.scrollHeight <= element.clientHeight) lower = middle;
        else upper = middle;
    }
    node.data = source.slice(0, ends[lower]) + "...";
}

function schedulePreview(element) {
    pending.add(element);
    if (frame) return;

    frame = requestAnimationFrame(() => {
        frame = 0;
        for (const preview of pending) {
            if (widths.has(preview)) updatePreview(preview);
        }
        pending.clear();
    });
}

const resize = new ResizeObserver(entries => {
    for (const { target, contentRect: { width } } of entries) {
        if (!widths.has(target) || widths.get(target) === width) continue;
        widths.set(target, width);
        schedulePreview(target);
    }
});

function observePreviews() {
    for (const element of widths.keys()) {
        if (catalogue.contains(element)) continue;
        resize.unobserve(element);
        widths.delete(element);
    }
    for (const element of catalogue.querySelectorAll(selector)) {
        if (widths.has(element)) continue;
        widths.set(element, null);
        resize.observe(element);
    }
}

const mutations = new MutationObserver(records => {
    observePreviews();
    for (const record of records) {
        if (record.type === "attributes" && widths.has(record.target)) schedulePreview(record.target);
    }
});
const refreshFonts = () => {
    for (const element of widths.keys()) schedulePreview(element);
};

observePreviews();
mutations.observe(catalogue, { childList: true, subtree: true, attributeFilter: ["data-description-preview"] });
document.fonts.addEventListener("loadingdone", refreshFonts);

try {
    await dioxus.recv();
} finally {
    cancelAnimationFrame(frame);
    resize.disconnect();
    mutations.disconnect();
    document.fonts.removeEventListener("loadingdone", refreshFonts);
}
