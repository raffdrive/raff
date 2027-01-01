package app.raffdrive.view;

import android.graphics.Bitmap;
import android.os.ParcelFileDescriptor;

/** What the app asks the process that reads PDFs. */
interface PdfPages {
    /** How many pages it has. Less than one means that it cannot be read, and why. */
    int open(in ParcelFileDescriptor file, @nullable String password);

    /** How high a page is if it is one wide. */
    float height(int page);

    Bitmap draw(int page, int width);
}
