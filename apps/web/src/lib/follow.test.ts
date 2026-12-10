import assert from "node:assert/strict";
import { beforeEach, mock, test } from "node:test";
import { follow, REFRESH_MS, type Next } from "./follow.ts";

// The part of a document follow() watches
class Page extends EventTarget {
    hidden = false;
    show(visible: boolean) {
        this.hidden = !visible;
        this.dispatchEvent(new Event("visibilitychange"));
    }
}

// Follows a server that answers when the test says so
function following(next: Next = "again") {
    const page = new Page();
    const heard: string[] = [];
    const answers: ((value: string) => void)[] = [];
    let asked = 0;
    const stop = follow(
        () => {
            asked++;
            return new Promise<string>((resolve) => answers.push(resolve));
        },
        (value) => {
            heard.push(value);
            return next;
        },
        page,
    );
    const answer = async (value: string) => {
        answers.shift()?.(value);
        await new Promise(setImmediate);
    };
    return { page, heard, asked: () => asked, answer, stop };
}

beforeEach(() => {
    mock.timers.reset();
    mock.timers.enable({ apis: ["setTimeout"] });
});

test("the next read waits for the answer to the one before", async () => {
    const { heard, asked, answer } = following();
    assert.equal(asked(), 0);
    mock.timers.tick(REFRESH_MS);
    mock.timers.tick(REFRESH_MS * 3);
    assert.equal(asked(), 1);
    await answer("first");
    mock.timers.tick(REFRESH_MS);
    assert.equal(asked(), 2);
    assert.deepEqual(heard, ["first"]);
});

test("a hidden page reads nothing, and reads at once when shown again", async () => {
    const { page, asked, answer } = following();
    page.show(false);
    mock.timers.tick(REFRESH_MS * 10);
    assert.equal(asked(), 0);
    page.show(true);
    assert.equal(asked(), 1);
    // Hidden and shown during a read: still one at a time
    page.show(false);
    page.show(true);
    assert.equal(asked(), 1);
    await answer("first");
    mock.timers.tick(REFRESH_MS);
    assert.equal(asked(), 2);
});

test("a page hidden during a read stays quiet after the answer", async () => {
    const { page, asked, answer } = following();
    mock.timers.tick(REFRESH_MS);
    page.show(false);
    await answer("first");
    mock.timers.tick(REFRESH_MS * 10);
    assert.equal(asked(), 1);
});

test("an answer that ends it is the last read", async () => {
    const { page, asked, answer } = following("stop");
    mock.timers.tick(REFRESH_MS);
    await answer("refused");
    mock.timers.tick(REFRESH_MS * 10);
    page.show(true);
    assert.equal(asked(), 1);
});

test("once stopped, an answer still on its way is dropped", async () => {
    const { page, heard, asked, answer, stop } = following();
    mock.timers.tick(REFRESH_MS);
    stop();
    await answer("late");
    mock.timers.tick(REFRESH_MS * 10);
    page.show(true);
    assert.deepEqual(heard, []);
    assert.equal(asked(), 1);
});
