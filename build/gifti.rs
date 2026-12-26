// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::source::replace_once;

/// Patches `gifti_xml.c` so that it decodes the whole text of an element at once.
///
/// An array with damaged data gets no data, and a damaged transform gets a value that is not
/// finite. The patched reader skips misplaced and unknown elements.
pub(crate) fn patch_data_decoding(source: &str) -> String {
    // White space must follow each number. The upstream reader reads `4.5.5` as two numbers.
    let number_end = "if( p1 == p2 ) break;";
    assert!(source.contains(number_end), "GIFTI number reader changed");
    let mut patched = source.replace(
        number_end,
        "if( p1 == p2 || (*p2 && !isspace((unsigned char)*p2)) ) break;",
    );
    for (upstream, replacement) in [
        (
            "/* GIFTI XML global struct and access functions */",
            "/* GIFTI XML global struct and access functions */\n#include \"data_text.h\"",
        ),
        // Collect the text of each data and matrix element.
        (
            "    if( ! xd->dstore ) {",
            "    neuroimg_text_start();\n    if( ! xd->dstore ) {",
        ),
        // Reject an array with more than one data element.
        (
            "    if( gifti_add_empty_darray(xd->gim, 1) ) return 1;",
            "    if( gifti_add_empty_darray(xd->gim, 1) ) return 1;
    neuroimg_data_elements = 0;",
        ),
        (
            "    da->data = calloc(da->nvals, da->nbyper);",
            "    if( neuroimg_data_elements++ > 0 ) {
        free(da->data);
        da->data = NULL;
        xd->skip = xd->depth;
        return 1;
    }
    da->data = calloc(da->nvals, da->nbyper);",
        ),
        (
            "    /* just make sure we have a text buffer to work with */\n    if( !xd->xdata",
            "    neuroimg_text_start();\n    if( !xd->xdata",
        ),
        (
            "(void)append_to_data(xd, cdata, length);",
            "neuroimg_text_add(cdata, length);",
        ),
        (
            "(void)append_to_xform(xd, cdata, length);",
            "neuroimg_text_add(cdata, length);",
        ),
        (
            "    (void)epush(xd, GXML_ETYPE_CDATA, enames[GXML_ETYPE_CDATA], NULL);",
            "    neuroimg_text_section_start(xd);
    (void)epush(xd, GXML_ETYPE_CDATA, enames[GXML_ETYPE_CDATA], NULL);",
        ),
        // Decode the text when its element ends.
        (
            "if( da->data && xd->dind == 0 ) {",
            "if( da->data && !neuroimg_decode_data(xd, da) ) {",
        ),
        (
            "uncompress(da->data, &outlen, (Bytef*)xd->zdata, xd->dind);",
            "uncompress(da->data, &outlen, (Bytef*)xd->zdata, (uLong)neuroimg_zlib_bytes);",
        ),
        (
            "        if( olen != da->nvals*da->nbyper ) {",
            "        if( rv != Z_OK || olen != da->nvals*da->nbyper ) {
            free(da->data);
            da->data = NULL;",
        ),
        // Surface::validate rejects a transform that is not finite.
        (
            "    if( gifti_add_empty_CS(da) ) return 1;",
            "    if( gifti_add_empty_CS(da) ) return 1;
    da->coordsys[da->numCS-1]->xform[0][0] = NAN;",
        ),
        (
            "            case GXML_ETYPE_DATAARRAY  :\n                pop_darray(xd);",
            "            case GXML_ETYPE_MATRIXDATA :
                da = xd->gim->darray[xd->gim->numDA-1];
                if( !neuroimg_decode_transform(xd) )
                    da->coordsys[da->numCS-1]->xform[0][0] = NAN;
                break;
            case GXML_ETYPE_DATAARRAY  :\n                pop_darray(xd);",
        ),
        // The upstream handler drops an entity that the file declares, such as `&five;`.
        (
            "XML_SetDefaultHandler(parser, cb_default);",
            "XML_SetDefaultHandlerExpand(parser, cb_default);",
        ),
        // Skip an element with a wrong parent, which can lack the data array that later code needs.
        // Keep a character data (CDATA) section. The upstream check also reports one inside a Data
        // element, where it is valid.
        (
            "    if( !stack_is_valid(xd) ) return 1;",
            "    if( !stack_is_valid(xd) ) { xd->skip = xd->depth; return 1; }",
        ),
        (
            "\n    return valid;\n",
            "\n    return valid && (!bad_parent || etype == GXML_ETYPE_CDATA);\n",
        ),
        // Inside a skipped element, no array exists for the code that ends an element.
        (
            "    } else {    /* may ",
            "    } else if( !xd->skip ) {    /* may ",
        ),
        // Count the elements that are too deep to store, so that each end matches its start.
        (
            "        fprintf(stderr,\"** push: stack depth",
            "        neuroimg_excess_depth++;\n        fprintf(stderr,\"** push: stack depth",
        ),
        (
            "    xd->cdata = NULL;                   /* clear fields for future use */",
            "    if( neuroimg_excess_depth > 0 ) { neuroimg_excess_depth--; return 0; }
    if( neuroimg_text_element_end(xd, etype) )",
        ),
        (
            "    dp->depth = 0;",
            "    dp->depth = 0;\n    neuroimg_excess_depth = 0;\n    neuroimg_section_end = -1;",
        ),
        // A repeated text element replaces the earlier text, which must first be freed.
        (
            "    xd->cdata = &md->name[md->length-1];",
            "    free(md->name[md->length-1]);\n    xd->cdata = &md->name[md->length-1];",
        ),
        (
            "    xd->cdata = &md->value[md->length-1];",
            "    free(md->value[md->length-1]);\n    xd->cdata = &md->value[md->length-1];",
        ),
        (
            "    xd->cdata = &xd->gim->darray[xd->gim->numDA-1]->coordsys[CSind]->dataspace;",
            "    free(xd->gim->darray[xd->gim->numDA-1]->coordsys[CSind]->dataspace);
    xd->cdata = &xd->gim->darray[xd->gim->numDA-1]->coordsys[CSind]->dataspace;",
        ),
        (
            "    xd->cdata = &xd->gim->darray[xd->gim->numDA-1]->coordsys[CSind]->xformspace;",
            "    free(xd->gim->darray[xd->gim->numDA-1]->coordsys[CSind]->xformspace);
    xd->cdata = &xd->gim->darray[xd->gim->numDA-1]->coordsys[CSind]->xformspace;",
        ),
        // Free the collected text with the other buffers of the reader.
        (
            "    if( xd->ddata ){ free(xd->ddata); xd->ddata = NULL; } /* Data buffer   */",
            "    if( xd->ddata ){ free(xd->ddata); xd->ddata = NULL; } /* Data buffer   */
    neuroimg_text_start();",
        ),
    ] {
        patched = replace_once(&patched, upstream, replacement);
    }
    patched
}

/// Corrects the passages in `gifti_xml.c` that compilers warn about, without a change in behavior.
pub(crate) fn patch_compiler_warnings(source: &str) -> String {
    let mut patched = source.to_owned();
    for (upstream, replacement) in [
        ("/* whine and fall through */", "/* fall through */"),
        // The indentation wrongly places the call under the condition above it.
        (
            "                /* (subtract unused+1, since 1 bytes is saved for null */
                memmove(xd->xdata, xd->xdata+xd->xlen -(unused+1) -xd->doff,
                        xd->doff);",
            "            /* (subtract unused+1, since 1 bytes is saved for null */
            memmove(xd->xdata, xd->xdata+xd->xlen -(unused+1) -xd->doff,
                    xd->doff);",
        ),
        // The third byte of a partial block is never used.
        (
            "        unsigned char a, b, c;
        GII_B64_decode4(din[0],din[1],din[2],din[3], a, b, c);",
            "        unsigned char block[3];
        GII_B64_decode4(din[0],din[1],din[2],din[3], block[0], block[1], block[2]);",
        ),
        ("[0] = a;", "[0] = block[0];"),
        ("[1] = b;", "[1] = block[1];"),
    ] {
        patched = replace_once(&patched, upstream, replacement);
    }
    // Expat marks the function without the suffix as deprecated.
    let line_number = "XML_GetCurrentLineNumber(parser)";
    assert_eq!(
        patched.matches(line_number).count(),
        2,
        "GIFTI line numbers changed"
    );
    patched.replace(line_number, "XML_GetCurrentLineNumber64(parser)")
}

/// Patches the file reader in `gifti_xml.c` so that it accepts gzip-compressed files.
///
/// zlib also reads a file that is not compressed.
pub(crate) fn patch_file_reader(source: &str) -> String {
    let start = source
        .find("gifti_image * gxml_read_image(const char * fname, int read_data,\n")
        .expect("GIFTI file reader changed");
    let end = source
        .find("gifti_image * gxml_read_image_buf(const char * buf_in, long long bin_len,\n")
        .expect("GIFTI buffer reader changed");
    let mut reader = source[start..end].replace("fclose(fp)", "gzclose(fp)");
    for (upstream, replacement) in [
        ("    unsigned     blen;", "    int          blen;"),
        ("    FILE       * fp;", "    gzFile       fp;"),
        ("fopen(fname, \"r\")", "gzopen(fname, \"rb\")"),
        (
            "        blen = fread(buf, 1, bsize, fp);",
            "        blen = neuroimg_read_part(fp, buf, bsize);
        if( blen < 0 ) {
            fprintf(stderr,\"** failed to read '%s'\\n\", fname);
            gifti_free_image(xd->gim);
            xd->gim = NULL;
            break;
        }",
        ),
    ] {
        reader = replace_once(&reader, upstream, replacement);
    }
    format!("{}{reader}{}", &source[..start], &source[end..])
}
