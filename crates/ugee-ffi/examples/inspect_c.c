#include "ugee/ugee.h"

#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    UgeeEngine *engine = NULL;
    size_t required = 0;
    char *json = NULL;
    UgeeStatus status;

    if (argc != 2) {
        fprintf(stderr, "uso: ugee-inspect-c <arquivo>\n");
        return 2;
    }

    status = ugee_engine_create(NULL, &engine);
    if (status != UGEE_STATUS_OK) {
        fprintf(stderr, "falha ao criar engine: %u\n", (unsigned)status);
        return 3;
    }

    status = ugee_engine_inspect_file(engine, argv[1], NULL, 0, &required);
    if (status != UGEE_STATUS_BUFFER_TOO_SMALL && status != UGEE_STATUS_OK) {
        fprintf(stderr, "falha na inspeção: %u\n", (unsigned)status);
        ugee_engine_destroy(engine);
        return 4;
    }

    json = (char *)malloc(required + 1);
    if (json == NULL) {
        ugee_engine_destroy(engine);
        return 5;
    }
    status = ugee_engine_inspect_file(engine, argv[1], json, required, &required);
    if (status == UGEE_STATUS_OK) {
        json[required] = '\0';
        puts(json);
    }

    free(json);
    ugee_engine_destroy(engine);
    return status == UGEE_STATUS_OK ? 0 : 6;
}
