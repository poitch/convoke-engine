package org.jsoup;

/** The little that XMage asks of the library of this name: what a line of its log says without its colours. */
public class Jsoup {

    private final String text;

    private Jsoup(String text) {
        this.text = text;
    }

    public static Jsoup parse(String html) {
        return new Jsoup(html);
    }

    public String text() {
        return text
                .replaceAll("<[^>]*>", "")
                .replace("&nbsp;", " ")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&")
                .replaceAll("\\s+", " ")
                .trim();
    }
}
