#define UNICODE
#define _UNICODE
#include <windows.h>
#include <stdio.h>

int wmain(int argc, wchar_t* argv[])
{

    wprintf(L"==== GetCommandLineW ====\n");
    wprintf(L"%s\n", GetCommandLineW());
    wprintf(L"\n");


    wprintf(L"==== argv ====\n");
    wprintf(L"argc = %d\n", argc);
    for (int i = 0; i < argc; ++i)
    {
        wprintf(L"argv[%d] = [%s]\n", i, argv[i]);
    }

    return 0;
}
