/* Does nothing but return 42: shows that main()'s return value becomes the
 * exit status of `rvemu run` (crt0 passes it to the exit environment call). */

int main(void)
{
    return 42;
}
